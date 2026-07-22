use rustls::{
    DigitallySignedStruct, DistinguishedName, SignatureScheme,
    client::danger::HandshakeSignatureValid,
    server::danger::{ClientCertVerified, ClientCertVerifier},
};
use std::{
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    sync::Arc,
};

use rcgen::{CertificateParams, DnType, KeyPair, SanType};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, UnixTime},
    version::{TLS12, TLS13},
};
use rustls_pemfile::Item;
use time::OffsetDateTime;

use crate::error::Result;

pub fn gen_cert(hostname: &str, out_dir: &Path) -> Result<()> {
    let key_pair = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;

    let now = OffsetDateTime::now_utc();
    let not_before = rcgen::date_time_ymd(now.year(), now.month().into(), now.day());
    let not_after = rcgen::date_time_ymd(now.year() + 10, now.month().into(), now.day());

    let mut params = CertificateParams::new(vec![hostname.to_owned()])?;
    params.subject_alt_names = vec![SanType::DnsName(hostname.to_owned().try_into()?)];
    params.not_before = not_before;
    params.not_after = not_after;

    let mut dn = rcgen::DistinguishedName::new();
    dn.push(DnType::CommonName, hostname);
    params.distinguished_name = dn;

    let cert = params.self_signed(&key_pair)?;

    fs::create_dir_all(out_dir)?;

    let cert_path = out_dir.join("cert.pem");
    let key_path = out_dir.join("key.pem");

    fs::write(&cert_path, cert.pem())?;
    fs::write(&key_path, key_pair.serialize_pem())?;

    set_permissions_0640(&cert_path)?;
    set_permissions_0640(&key_path)?;

    println!("wrote {} and {}", cert_path.display(), key_path.display());

    Ok(())
}

#[derive(Debug)]
struct AcceptAnyClientVerifier;

impl ClientCertVerifier for AcceptAnyClientVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        false
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> std::result::Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ED25519,
        ]
    }
}

pub fn build_server_config(cert_path: &PathBuf, key_path: &PathBuf) -> Result<Arc<ServerConfig>> {
    let cert_file = fs::File::open(cert_path).map_err(|e| {
        crate::error::WyrmError::Config(format!("cannot open cert {}: {e}", cert_path.display()))
    })?;
    let key_file = fs::File::open(key_path).map_err(|e| {
        crate::error::WyrmError::Config(format!("cannot open key {}: {e}", key_path.display()))
    })?;

    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut BufReader::new(cert_file))
        .collect::<std::result::Result<_, _>>()
        .map_err(|e| {
            crate::error::WyrmError::Config(format!("invalid cert {}: {e}", cert_path.display()))
        })?;

    let key = load_private_key(&mut BufReader::new(key_file)).map_err(|e| {
        crate::error::WyrmError::Config(format!("invalid key {}: {e}", key_path.display()))
    })?;

    let config = ServerConfig::builder_with_protocol_versions(&[&TLS12, &TLS13])
        .with_client_cert_verifier(Arc::new(AcceptAnyClientVerifier))
        .with_single_cert(certs, key)?;

    Ok(Arc::new(config))
}

fn load_private_key(
    reader: &mut BufReader<fs::File>,
) -> std::result::Result<PrivateKeyDer<'static>, String> {
    for item in rustls_pemfile::read_all(reader) {
        match item {
            Ok(Item::Pkcs1Key(key)) => return Ok(PrivateKeyDer::Pkcs1(key)),
            Ok(Item::Pkcs8Key(key)) => return Ok(PrivateKeyDer::Pkcs8(key)),
            Ok(Item::Sec1Key(key)) => return Ok(PrivateKeyDer::Sec1(key)),
            Ok(_) => {}

            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no private key found in PEM file".to_owned())
}

#[cfg(unix)]
fn set_permissions_0640(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o640))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_permissions_0640(_path: &Path) -> Result<()> {
    Ok(())
}
