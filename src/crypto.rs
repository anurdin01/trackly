use age::secrecy::ExposeSecret;

pub fn generate_keypair() -> Result<(String, String), String> {
    let identity = age::x25519::Identity::generate();
    let private_key = identity.to_string().expose_secret().to_string();
    let public_key = identity.to_public().to_string();
    Ok((private_key, public_key))
}

pub fn encrypt(plaintext: &[u8], recipient: &str) -> Result<Vec<u8>, String> {
    let recipient: age::x25519::Recipient = recipient
        .parse()
        .map_err(|error| format!("invalid recipient: {error}"))?;
    let encryptor =
        age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
            .map_err(|error| format!("failed to build encryptor: {error}"))?;
    let mut output = Vec::new();
    let mut writer = encryptor
        .wrap_output(&mut output)
        .map_err(|error| format!("failed to wrap output: {error}"))?;
    std::io::Write::write_all(&mut writer, plaintext)
        .map_err(|error| format!("failed to write ciphertext: {error}"))?;
    writer
        .finish()
        .map_err(|error| format!("failed to finish encryption: {error}"))?;
    Ok(output)
}

pub fn decrypt(ciphertext: &[u8], private_key: &str) -> Result<Vec<u8>, String> {
    let identity: age::x25519::Identity = private_key
        .parse()
        .map_err(|error| format!("invalid private key: {error}"))?;
    age::decrypt(&identity, ciphertext).map_err(|error| format!("failed to decrypt: {error}"))
}
