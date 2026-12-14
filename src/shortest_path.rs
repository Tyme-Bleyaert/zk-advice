//! Linear-time shortest-path verification over compressed sparse row graphs.

use alloc::{collections::BinaryHeap, vec, vec::Vec};
use core::cmp::Reverse;

use crate::{HintWriter, VerifyError};

/// Distance sentinel for a vertex with no representable path.
pub const UNREACHABLE: u64 = u64::MAX;
/// Sentinel used by parent, parent-edge, and unreachable-depth arrays.
pub const NONE: u32 = u32::MAX;

/// A directed weighted edge. The source is implicit in the CSR row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Edge {
    /// Destination vertex.
    pub target: u32,
    /// Non-negative edge weight.
    pub weight: u64,
}

/// A directed graph in compressed sparse row form with validated offsets and targets.
#[derive(Clone, Copy, Debug)]
pub struct Graph<'a> {
    offsets: &'a [u32],
    edges: &'a [Edge],
}

impl<'a> Graph<'a> {
    /// Validates and constructs a CSR graph.
    ///
    /// `offsets` must have `V + 1` entries, start at zero, be nondecreasing,
    /// and end at `edges.len()`. `u32::MAX` is reserved as a witness sentinel,
    /// so vertex and edge counts must be lower. Every edge target must be less
    /// than the vertex count, making the graph valid by construction.
    pub fn new(offsets: &'a [u32], edges: &'a [Edge]) -> Result<Self, VerifyError> {
        if offsets.is_empty() {
            return Err(VerifyError::InvalidInput("CSR offsets are empty"));
        }
        let vertex_count = offsets.len() - 1;
        if vertex_count >= u32::MAX as usize {
            return Err(VerifyError::InvalidInput("too many vertices"));
        }
        if edges.len() >= u32::MAX as usize {
            return Err(VerifyError::InvalidInput("too many edges"));
        }
        if offsets[0] != 0 {
            return Err(VerifyError::InvalidInput("CSR offsets must start at zero"));
        }
        let edge_count =
            u32::try_from(edges.len()).map_err(|_| VerifyError::InvalidInput("too many edges"))?;
        if offsets[offsets.len() - 1] != edge_count {
            return Err(VerifyError::InvalidInput(
                "CSR final offset is not the edge count",
            ));
        }
        if offsets.windows(2).any(|pair| pair[0] > pair[1]) {
            return Err(VerifyError::InvalidInput("CSR offsets decrease"));
        }
        if edges
            .iter()
            .any(|edge| edge.target as usize >= vertex_count)
        {
            return Err(VerifyError::InvalidInput("edge target out of bounds"));
        }
        Ok(Self { offsets, edges })
    }

    /// Returns the number of vertices.
    #[must_use]
    pub const fn vertex_count(&self) -> usize {
        self.offsets.len() - 1
    }

    /// Returns the CSR offsets.
    #[must_use]
    pub const fn offsets(&self) -> &'a [u32] {
        self.offsets
    }

    /// Returns the edge array.
    #[must_use]
    pub const fn edges(&self) -> &'a [Edge] {
        self.edges
    }

    fn edge_range(&self, vertex: usize) -> core::ops::Range<usize> {
        self.offsets[vertex] as usize..self.offsets[vertex + 1] as usize
    }
}

/// All arrays needed to verify shortest paths in `O(V + E)` time.
///
/// Only `distances` is canonical. Parents, parent edges, and depths are
/// prover-chosen witnesses; equal-cost paths can produce different valid values.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShortestPathWitness {
    /// Distances from the source, with [`UNREACHABLE`] as the sentinel.
    pub distances: Vec<u64>,
    /// Prover-chosen previous vertex on a shortest path, or [`NONE`].
    pub parents: Vec<u32>,
    /// Prover-chosen global CSR edge index for each parent link, or [`NONE`].
    pub parent_edges: Vec<u32>,
    /// Prover-chosen parent-link depth, or [`NONE`] when unreachable.
    pub depths: Vec<u32>,
}

trait WitnessView {
    fn distance(&self, vertex: usize) -> u64;
    fn parent(&self, vertex: usize) -> u32;
    fn parent_edge(&self, vertex: usize) -> u32;
    fn depth(&self, vertex: usize) -> u32;
}

impl WitnessView for ShortestPathWitness {
    fn distance(&self, vertex: usize) -> u64 {
        self.distances[vertex]
    }

    fn parent(&self, vertex: usize) -> u32 {
        self.parents[vertex]
    }

    fn parent_edge(&self, vertex: usize) -> u32 {
        self.parent_edges[vertex]
    }

    fn depth(&self, vertex: usize) -> u32 {
        self.depths[vertex]
    }
}

struct SliceWitness<'a> {
    distances: &'a [u64],
    parents: &'a [u32],
    parent_edges: &'a [u32],
    depths: &'a [u32],
}

impl WitnessView for SliceWitness<'_> {
    fn distance(&self, vertex: usize) -> u64 {
        self.distances[vertex]
    }

    fn parent(&self, vertex: usize) -> u32 {
        self.parents[vertex]
    }

    fn parent_edge(&self, vertex: usize) -> u32 {
        self.parent_edges[vertex]
    }

    fn depth(&self, vertex: usize) -> u32 {
        self.depths[vertex]
    }
}

struct RawWitness<'a> {
    distances: &'a [u8],
    parents: &'a [u8],
    parent_edges: &'a [u8],
    depths: &'a [u8],
}

impl RawWitness<'_> {
    fn u64_at(bytes: &[u8], index: usize) -> u64 {
        let offset = index * 8;
        u64::from_le_bytes(
            bytes[offset..offset + 8]
                .try_into()
                .expect("raw witness lengths were checked"),
        )
    }

    fn u32_at(bytes: &[u8], index: usize) -> u32 {
        let offset = index * 4;
        u32::from_le_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .expect("raw witness lengths were checked"),
        )
    }
}

impl WitnessView for RawWitness<'_> {
    fn distance(&self, vertex: usize) -> u64 {
        Self::u64_at(self.distances, vertex)
    }

    fn parent(&self, vertex: usize) -> u32 {
        Self::u32_at(self.parents, vertex)
    }

    fn parent_edge(&self, vertex: usize) -> u32 {
        Self::u32_at(self.parent_edges, vertex)
    }

    fn depth(&self, vertex: usize) -> u32 {
        Self::u32_at(self.depths, vertex)
    }
}

/// Verifies shortest distances and their parent-chain certificates.
///
/// Parent edges prove that every finite distance is attainable. Strictly
/// increasing depths rule out parent cycles, including zero-weight cycles.
/// Finally, every graph edge checks `dist[v] <= dist[u] + weight`, proving that
/// no shorter representable path exists. Addition is checked; sums greater
/// than or equal to `u64::MAX` are outside the representable distance domain.
/// No parent chain is walked, so verification remains `O(V + E)`. Only the
/// distances are unique; do not treat any parent-tree field as canonical.
pub fn verify_shortest_path(
    graph: Graph<'_>,
    source: u32,
    witness: &ShortestPathWitness,
) -> Result<(), VerifyError> {
    verify_shortest_path_slices(
        graph,
        source,
        &witness.distances,
        &witness.parents,
        &witness.parent_edges,
        &witness.depths,
    )
}

/// Verifies shortest distances and parent-chain certificates directly from
/// borrowed slices without copying or decoding bytes.
pub fn verify_shortest_path_slices(
    graph: Graph<'_>,
    source: u32,
    distances: &[u64],
    parents: &[u32],
    parent_edges: &[u32],
    depths: &[u32],
) -> Result<(), VerifyError> {
    let vertex_count = graph.vertex_count();
    if source as usize >= vertex_count {
        return Err(VerifyError::InvalidInput("source vertex out of bounds"));
    }
    if distances.len() != vertex_count
        || parents.len() != vertex_count
        || parent_edges.len() != vertex_count
        || depths.len() != vertex_count
    {
        return Err(VerifyError::InvalidHint(
            "shortest-path array length mismatch",
        ));
    }
    let witness = SliceWitness {
        distances,
        parents,
        parent_edges,
        depths,
    };
    verify_witness_view(graph, source, &witness)
}

fn verify_witness_view(
    graph: Graph<'_>,
    source: u32,
    witness: &impl WitnessView,
) -> Result<(), VerifyError> {
    let vertex_count = graph.vertex_count();
    let source_index = source as usize;
    if source_index >= vertex_count {
        return Err(VerifyError::InvalidInput("source vertex out of bounds"));
    }

    if witness.distance(source_index) != 0
        || witness.parent(source_index) != NONE
        || witness.parent_edge(source_index) != NONE
        || witness.depth(source_index) != 0
    {
        return Err(VerifyError::InvalidHint("invalid source witness"));
    }

    for vertex in 0..vertex_count {
        if vertex == source_index {
            continue;
        }
        let distance = witness.distance(vertex);
        if distance == UNREACHABLE {
            if witness.parent(vertex) != NONE
                || witness.parent_edge(vertex) != NONE
                || witness.depth(vertex) != NONE
            {
                return Err(VerifyError::InvalidHint("unreachable vertex has a parent"));
            }
            continue;
        }

        let parent = witness.parent(vertex) as usize;
        if parent >= vertex_count {
            return Err(VerifyError::InvalidHint("parent vertex out of bounds"));
        }
        if witness.depth(vertex) == 0 || witness.depth(vertex) == NONE {
            return Err(VerifyError::InvalidHint("invalid reachable depth"));
        }
        if witness.depth(parent).checked_add(1) != Some(witness.depth(vertex)) {
            return Err(VerifyError::InvalidHint("parent depth is inconsistent"));
        }

        let edge_index = witness.parent_edge(vertex) as usize;
        if edge_index >= graph.edges.len() || !graph.edge_range(parent).contains(&edge_index) {
            return Err(VerifyError::InvalidHint(
                "parent edge is outside the parent CSR row",
            ));
        }
        let edge = graph.edges[edge_index];
        if edge.target as usize != vertex {
            return Err(VerifyError::InvalidHint("parent edge has the wrong target"));
        }
        let expected_distance = witness
            .distance(parent)
            .checked_add(edge.weight)
            .filter(|&candidate| candidate < UNREACHABLE);
        if expected_distance != Some(distance) {
            return Err(VerifyError::InvalidHint("parent distance is inconsistent"));
        }
    }

    for source_vertex in 0..vertex_count {
        let distance = witness.distance(source_vertex);
        if distance == UNREACHABLE {
            continue;
        }
        for edge_index in graph.edge_range(source_vertex) {
            let edge = graph.edges[edge_index];
            let target = edge.target as usize;
            if let Some(candidate) = distance
                .checked_add(edge.weight)
                .filter(|&candidate| candidate < UNREACHABLE)
            {
                if witness.distance(target) > candidate {
                    return Err(VerifyError::InvalidHint(
                        "an edge improves a claimed distance",
                    ));
                }
            }
        }
    }

    Ok(())
}

/// Computes a shortest-path witness with Dijkstra's algorithm.
///
/// Only paths with total distance strictly less than `u64::MAX` are
/// representable. The result is untrusted until checked by
/// [`verify_shortest_path`].
pub fn shortest_path(graph: Graph<'_>, source: u32) -> Result<ShortestPathWitness, VerifyError> {
    let vertex_count = graph.vertex_count();
    let source_index = source as usize;
    if source_index >= vertex_count {
        return Err(VerifyError::InvalidInput("source vertex out of bounds"));
    }

    let mut witness = ShortestPathWitness {
        distances: vec![UNREACHABLE; vertex_count],
        parents: vec![NONE; vertex_count],
        parent_edges: vec![NONE; vertex_count],
        depths: vec![NONE; vertex_count],
    };
    witness.distances[source_index] = 0;
    witness.depths[source_index] = 0;

    let mut queue = BinaryHeap::new();
    queue.push(Reverse((0_u64, source_index)));
    while let Some(Reverse((distance, vertex))) = queue.pop() {
        if distance != witness.distances[vertex] {
            continue;
        }
        for edge_index in graph.edge_range(vertex) {
            let edge = graph.edges[edge_index];
            let target = edge.target as usize;
            let Some(candidate) = distance.checked_add(edge.weight) else {
                continue;
            };
            if candidate < UNREACHABLE && candidate < witness.distances[target] {
                witness.distances[target] = candidate;
                witness.parents[target] = u32::try_from(vertex)
                    .map_err(|_| VerifyError::InvalidInput("too many vertices"))?;
                witness.parent_edges[target] = u32::try_from(edge_index)
                    .map_err(|_| VerifyError::InvalidInput("too many edges"))?;
                witness.depths[target] = witness.depths[vertex]
                    .checked_add(1)
                    .ok_or(VerifyError::InvalidInput("path depth overflow"))?;
                queue.push(Reverse((candidate, target)));
            }
        }
    }

    Ok(witness)
}

/// Encodes `distances`, `parents`, `parent_edges`, then `depths`, each as `V`
/// little-endian entries without a length prefix.
#[must_use]
pub fn encode_shortest_path_hint(witness: &ShortestPathWitness) -> Vec<u8> {
    let mut writer = HintWriter::with_capacity(witness.distances.len().saturating_mul(20));
    for &distance in &witness.distances {
        writer.write_u64(distance);
    }
    for &parent in &witness.parents {
        writer.write_u32(parent);
    }
    for &edge in &witness.parent_edges {
        writer.write_u32(edge);
    }
    for &depth in &witness.depths {
        writer.write_u32(depth);
    }
    writer.into_vec()
}

/// Decodes and verifies a shortest-path certificate, returning only the unique
/// distances. Prover-chosen parent-tree fields are deliberately not exposed.
pub fn verify_shortest_path_bytes(
    graph: Graph<'_>,
    source: u32,
    bytes: &[u8],
) -> Result<Vec<u64>, VerifyError> {
    let vertex_count = graph.vertex_count();
    if source as usize >= vertex_count {
        return Err(VerifyError::InvalidInput("source vertex out of bounds"));
    }
    let expected = vertex_count
        .checked_mul(20)
        .ok_or(VerifyError::InvalidInput("hint length overflow"))?;
    if bytes.len() < expected {
        return Err(VerifyError::UnexpectedEnd);
    }
    if bytes.len() > expected {
        return Err(VerifyError::TrailingBytes);
    }

    let distances_len = vertex_count * 8;
    let array_len = vertex_count * 4;
    let (distances, rest) = bytes.split_at(distances_len);
    let (parents, rest) = rest.split_at(array_len);
    let (parent_edges, depths) = rest.split_at(array_len);
    debug_assert_eq!(depths.len(), array_len);
    let witness = RawWitness {
        distances,
        parents,
        parent_edges,
        depths,
    };
    verify_witness_view(graph, source, &witness)?;
    Ok((0..vertex_count)
        .map(|vertex| witness.distance(vertex))
        .collect())
}
