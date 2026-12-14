use zk_advice_verify::{U256, VerifyError, verify_modinv_u256_bytes};

fn invalid_modulus() -> Result<(), Box<dyn std::error::Error>> {
    verify_modinv_u256_bytes(U256::ONE, U256::ZERO, &[])?;
    Ok(())
}

#[test]
fn verify_error_works_with_standard_error_erasure() {
    let error = invalid_modulus().unwrap_err();
    assert!(error.to_string().contains("modulus"));
    let source: &(dyn std::error::Error + 'static) = error.as_ref();
    assert!(source.source().is_none());
}

#[test]
fn display_distinguishes_public_input_from_hint_errors() {
    assert_eq!(
        VerifyError::UnexpectedEnd.to_string(),
        "unexpected end of hint"
    );
    assert_eq!(
        VerifyError::InvalidInput("bad modulus").to_string(),
        "invalid input: bad modulus"
    );
}
