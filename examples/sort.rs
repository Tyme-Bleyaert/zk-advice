use zk_advice_verify::{encode_sort_indices_hint, sort_indices, verify_sort_indices_bytes};

fn main() -> Result<(), zk_advice_verify::VerifyError> {
    let values = [9, 2, 9, 1];
    let witness = sort_indices(&values)?;
    let bytes = encode_sort_indices_hint(&witness);
    let sorted = verify_sort_indices_bytes(&values, &bytes)?;
    println!("values={values:?}, sorted indices={sorted:?}");
    Ok(())
}
