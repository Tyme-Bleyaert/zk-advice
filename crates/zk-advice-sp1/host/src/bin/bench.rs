use zk_advice_sp1_host::{
    OP_BENCH_ISQRT_U128, OP_BENCH_ISQRT_U256, OP_BENCH_MODINV_U256, OP_BENCH_SHORTEST_PATH,
    OP_BENCH_SORT, build_graph_input, build_isqrt_u128_inputs, build_isqrt_u256_inputs,
    build_modinv_input, build_sort_input, encode_u32_header, execute_guest,
};
use zk_advice_verify::{
    Graph, encode_modinv_hint, encode_shortest_path_hint, encode_sort_indices_hint, isqrt_u128,
    isqrt_u256, modinv_hint, shortest_path, sort_indices,
};

fn ratio(base: u64, alt: u64) -> String {
    if alt == 0 {
        "n/a".to_string()
    } else {
        format!("{:.2}x", base as f64 / alt as f64)
    }
}

fn main() {
    println!("# SP1 v6.10.0 Real Guest Execution Benchmark (Net of Startup & Input Setup)");
    println!();

    println!("## sort_indices (u64 elements)");
    println!(
        "| Case | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net gas | Hinted net gas (speedup) | Read net gas (speedup) |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for &(dist, dist_name) in &[(0_u32, "reverse"), (1, "random"), (2, "dups-16")] {
        for &n in &[16_u32, 64, 256, 1024] {
            let values = build_sort_input(n as usize, dist);
            let hint_bytes = encode_sort_indices_hint(&sort_indices(&values).unwrap());

            let setup = execute_guest(&[encode_u32_header(&[OP_BENCH_SORT, 3, n, dist])]).unwrap();
            let direct = execute_guest(&[encode_u32_header(&[OP_BENCH_SORT, 0, n, dist])]).unwrap();
            let hinted = execute_guest(&[encode_u32_header(&[OP_BENCH_SORT, 1, n, dist])]).unwrap();
            let read =
                execute_guest(&[encode_u32_header(&[OP_BENCH_SORT, 2, n, dist]), hint_bytes])
                    .unwrap();
            assert_eq!(setup.exit_code, 0);
            assert_eq!(direct.exit_code, 0);
            assert_eq!(hinted.exit_code, 0);
            assert_eq!(read.exit_code, 0);
            assert_eq!(direct.public_values, hinted.public_values);
            assert_eq!(direct.public_values, read.public_values);

            let dc = direct.cycles.saturating_sub(setup.cycles);
            let hc = hinted.cycles.saturating_sub(setup.cycles);
            let dg = direct.prover_gas.saturating_sub(setup.prover_gas);
            let hg = hinted.prover_gas.saturating_sub(setup.prover_gas);
            let rg = read.prover_gas.saturating_sub(setup.prover_gas);

            println!(
                "| {dist_name} N={n} | {} | {} | {} ({}) | {} | {} ({}) | {} ({}) |",
                setup.prover_gas,
                dc,
                hc,
                ratio(dc, hc),
                dg,
                hg,
                ratio(dg, hg),
                rg,
                ratio(dg, rg),
            );
        }
    }
    println!();

    println!("## isqrt_u128 (u128::isqrt vs read_isqrt_u128)");
    println!(
        "| Batch | Setup gas | Direct net cycles | Read net cycles (speedup) | Direct net gas | Read net gas (speedup) |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: |");
    for &count in &[1_u32, 16] {
        let values = build_isqrt_u128_inputs(count as usize);
        let mut read_frames = vec![encode_u32_header(&[OP_BENCH_ISQRT_U128, 1, count])];
        for v in values {
            read_frames.push(isqrt_u128(v).to_le_bytes().to_vec());
        }
        let setup = execute_guest(&[encode_u32_header(&[OP_BENCH_ISQRT_U128, 3, count])]).unwrap();
        let direct = execute_guest(&[encode_u32_header(&[OP_BENCH_ISQRT_U128, 0, count])]).unwrap();
        let read = execute_guest(&read_frames).unwrap();
        assert_eq!(setup.exit_code, 0);
        assert_eq!(direct.exit_code, 0);
        assert_eq!(read.exit_code, 0);
        assert_eq!(direct.public_values, read.public_values);

        let dc = direct.cycles.saturating_sub(setup.cycles);
        let rc = read.cycles.saturating_sub(setup.cycles);
        let dg = direct.prover_gas.saturating_sub(setup.prover_gas);
        let rg = read.prover_gas.saturating_sub(setup.prover_gas);

        println!(
            "| count={count} | {} | {} | {} ({}) | {} | {} ({}) |",
            setup.prover_gas,
            dc,
            rc,
            ratio(dc, rc),
            dg,
            rg,
            ratio(dg, rg),
        );
    }
    println!();

    println!("## isqrt_u256 (shift-and-subtract direct baseline vs hinted/read)");
    println!(
        "| Batch | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net gas | Hinted net gas (speedup) | Read net gas (speedup) |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for &count in &[1_u32, 16] {
        let values = build_isqrt_u256_inputs(count as usize);
        let mut read_frames = vec![encode_u32_header(&[OP_BENCH_ISQRT_U256, 2, count])];
        for v in values {
            read_frames.push(isqrt_u256(v).to_le_bytes().to_vec());
        }
        let setup = execute_guest(&[encode_u32_header(&[OP_BENCH_ISQRT_U256, 3, count])]).unwrap();
        let direct = execute_guest(&[encode_u32_header(&[OP_BENCH_ISQRT_U256, 0, count])]).unwrap();
        let hinted = execute_guest(&[encode_u32_header(&[OP_BENCH_ISQRT_U256, 1, count])]).unwrap();
        let read = execute_guest(&read_frames).unwrap();
        assert_eq!(setup.exit_code, 0);
        assert_eq!(direct.exit_code, 0);
        assert_eq!(hinted.exit_code, 0);
        assert_eq!(read.exit_code, 0);
        assert_eq!(direct.public_values, hinted.public_values);
        assert_eq!(direct.public_values, read.public_values);

        let dc = direct.cycles.saturating_sub(setup.cycles);
        let hc = hinted.cycles.saturating_sub(setup.cycles);
        let dg = direct.prover_gas.saturating_sub(setup.prover_gas);
        let hg = hinted.prover_gas.saturating_sub(setup.prover_gas);
        let rg = read.prover_gas.saturating_sub(setup.prover_gas);

        println!(
            "| count={count} | {} | {} | {} ({}) | {} | {} ({}) | {} ({}) |",
            setup.prover_gas,
            dc,
            hc,
            ratio(dc, hc),
            dg,
            hg,
            ratio(dg, hg),
            rg,
            ratio(dg, rg),
        );
    }
    println!();

    println!(
        "## modinv_u256 (division-free Binary Extended GCD baseline vs SP1 uint256 precompile verifier)"
    );
    println!(
        "| Case | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net gas | Hinted net gas (speedup) | Read net gas (speedup) |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for &(kind, name) in &[(0_u32, "coprime-256b"), (1, "non-coprime-256b")] {
        let (a, modulus) = build_modinv_input(kind);
        let hint_bytes = encode_modinv_hint(&modinv_hint(a, modulus).unwrap());
        let setup = execute_guest(&[encode_u32_header(&[OP_BENCH_MODINV_U256, 3, kind])]).unwrap();
        let direct = execute_guest(&[encode_u32_header(&[OP_BENCH_MODINV_U256, 0, kind])]).unwrap();
        let hinted = execute_guest(&[encode_u32_header(&[OP_BENCH_MODINV_U256, 1, kind])]).unwrap();
        let read = execute_guest(&[
            encode_u32_header(&[OP_BENCH_MODINV_U256, 2, kind]),
            hint_bytes,
        ])
        .unwrap();
        assert_eq!(setup.exit_code, 0);
        assert_eq!(direct.exit_code, 0);
        assert_eq!(hinted.exit_code, 0);
        assert_eq!(read.exit_code, 0);
        assert_eq!(direct.public_values, hinted.public_values);
        assert_eq!(direct.public_values, read.public_values);

        let dc = direct.cycles.saturating_sub(setup.cycles);
        let hc = hinted.cycles.saturating_sub(setup.cycles);
        let dg = direct.prover_gas.saturating_sub(setup.prover_gas);
        let hg = hinted.prover_gas.saturating_sub(setup.prover_gas);
        let rg = read.prover_gas.saturating_sub(setup.prover_gas);

        println!(
            "| {name} | {} | {} | {} ({}) | {} | {} ({}) | {} ({}) |",
            setup.prover_gas,
            dc,
            hc,
            ratio(dc, hc),
            dg,
            hg,
            ratio(dg, hg),
            rg,
            ratio(dg, rg),
        );
    }
    println!();

    println!("## shortest_path (CSR Dijkstra vs aligned slice verifier)");
    println!(
        "| Graph | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net gas | Hinted net gas (speedup) | Read net gas (speedup) |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for &(v, deg) in &[
        (64_u32, 4_u32),
        (256, 4),
        (1024, 4),
        (2048, 4),
        (256, 16),
        (1024, 16),
    ] {
        let (offsets, edges) = build_graph_input(v as usize, deg as usize);
        let graph = Graph::new(&offsets, &edges).unwrap();
        let hint_bytes = encode_shortest_path_hint(&shortest_path(graph, 0).unwrap());

        let setup =
            execute_guest(&[encode_u32_header(&[OP_BENCH_SHORTEST_PATH, 3, v, deg])]).unwrap();
        let direct =
            execute_guest(&[encode_u32_header(&[OP_BENCH_SHORTEST_PATH, 0, v, deg])]).unwrap();
        let hinted =
            execute_guest(&[encode_u32_header(&[OP_BENCH_SHORTEST_PATH, 1, v, deg])]).unwrap();
        let read = execute_guest(&[
            encode_u32_header(&[OP_BENCH_SHORTEST_PATH, 2, v, deg]),
            hint_bytes,
        ])
        .unwrap();
        assert_eq!(setup.exit_code, 0);
        assert_eq!(direct.exit_code, 0);
        assert_eq!(hinted.exit_code, 0);
        assert_eq!(read.exit_code, 0);
        assert_eq!(direct.public_values, hinted.public_values);
        assert_eq!(direct.public_values, read.public_values);

        let dc = direct.cycles.saturating_sub(setup.cycles);
        let hc = hinted.cycles.saturating_sub(setup.cycles);
        let dg = direct.prover_gas.saturating_sub(setup.prover_gas);
        let hg = hinted.prover_gas.saturating_sub(setup.prover_gas);
        let rg = read.prover_gas.saturating_sub(setup.prover_gas);

        println!(
            "| V={v}, E={} | {} | {} | {} ({}) | {} | {} ({}) | {} ({}) |",
            edges.len(),
            setup.prover_gas,
            dc,
            hc,
            ratio(dc, hc),
            dg,
            hg,
            ratio(dg, hg),
            rg,
            ratio(dg, rg),
        );
    }
}
