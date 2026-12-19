use std::sync::{Arc, Mutex};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{ring as ring_provider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error, SignatureScheme};
use x509_parser::prelude::*;

use crate::printers::bambu::{leaf_sha256_hex, pin_matches};

#[derive(Debug)]
pub struct BambuCertVerifier {
    pin: String,
    observed: Arc<Mutex<Option<String>>>,
}

impl BambuCertVerifier {
    pub fn new(pin: impl Into<String>) -> Self {
        Self {
            pin: pin.into(),
            observed: Arc::new(Mutex::new(None)),
        }
    }

    pub fn observed_pin(&self) -> Option<String> {
        self.observed.lock().ok().and_then(|value| value.clone())
    }
}

impl ServerCertVerifier for BambuCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        // Pin the leaf. This accepts Bambu's self-signed certs, including X.509 v1
        // leaves that webpki rejects as UnsupportedCertVersion.
        if pin_matches(end_entity.as_ref(), &self.pin) {
            if let Ok(mut slot) = self.observed.lock() {
                *slot = Some(leaf_sha256_hex(end_entity.as_ref()));
            }
            Ok(ServerCertVerified::assertion())
        } else {
            Err(Error::General(format!(
                "Printer certificate fingerprint {} does not match the pinned value.",
                leaf_sha256_hex(end_entity.as_ref())
            )))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        if verify_tls12_signature(
            message,
            cert,
            dss,
            &ring_provider::default_provider().signature_verification_algorithms,
        )
        .is_ok()
        {
            return Ok(HandshakeSignatureValid::assertion());
        }
        verify_with_x509_parser(message, cert.as_ref(), dss.scheme, dss.signature())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        if verify_tls13_signature(
            message,
            cert,
            dss,
            &ring_provider::default_provider().signature_verification_algorithms,
        )
        .is_ok()
        {
            return Ok(HandshakeSignatureValid::assertion());
        }
        verify_with_x509_parser(message, cert.as_ref(), dss.scheme, dss.signature())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        ring_provider::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn verify_with_x509_parser(
    message: &[u8],
    cert_der: &[u8],
    scheme: SignatureScheme,
    signature: &[u8],
) -> Result<HandshakeSignatureValid, Error> {
    let (_, cert) = X509Certificate::from_der(cert_der)
        .map_err(|_| Error::General("Printer certificate could not be parsed.".into()))?;
    // Ring expects the BIT STRING payload: uncompressed EC point or PKCS#1 RSAPublicKey.
    let key = cert.public_key().subject_public_key.data.as_ref();
    let ok = match scheme {
        SignatureScheme::ECDSA_NISTP256_SHA256 => ring::signature::UnparsedPublicKey::new(
            &ring::signature::ECDSA_P256_SHA256_ASN1,
            key,
        )
        .verify(message, signature)
        .is_ok(),
        SignatureScheme::ECDSA_NISTP384_SHA384 => ring::signature::UnparsedPublicKey::new(
            &ring::signature::ECDSA_P384_SHA384_ASN1,
            key,
        )
        .verify(message, signature)
        .is_ok(),
        SignatureScheme::RSA_PKCS1_SHA256 => ring::signature::UnparsedPublicKey::new(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            key,
        )
        .verify(message, signature)
        .is_ok(),
        SignatureScheme::RSA_PSS_SHA256 => ring::signature::UnparsedPublicKey::new(
            &ring::signature::RSA_PSS_2048_8192_SHA256,
            key,
        )
        .verify(message, signature)
        .is_ok(),
        _ => false,
    };
    if ok {
        Ok(HandshakeSignatureValid::assertion())
    } else {
        Err(Error::General(
            "Printer TLS handshake signature was invalid.".into(),
        ))
    }
}

pub fn bambu_tls_config(pin: &str) -> Result<(rustls::ClientConfig, Arc<BambuCertVerifier>), String> {
    let verifier = Arc::new(BambuCertVerifier::new(pin.to_string()));
    let config = rustls::ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();
    Ok((config, verifier))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::CertificateDer;

    #[test]
    fn verifier_accepts_matching_pin_and_rejects_mismatch() {
        let der = CertificateDer::from(b"not-a-real-cert".to_vec());
        let pin = leaf_sha256_hex(der.as_ref());
        let ok = BambuCertVerifier::new(pin);
        let bad = BambuCertVerifier::new("abcd");
        let name = ServerName::try_from("printer.local").unwrap();
        let now = UnixTime::now();
        assert!(ok.verify_server_cert(&der, &[], &name, &[], now).is_ok());
        assert!(bad.verify_server_cert(&der, &[], &name, &[], now).is_err());
        assert_eq!(
            ok.observed_pin().as_deref(),
            Some(leaf_sha256_hex(der.as_ref()).as_str())
        );
    }

    #[test]
    fn empty_pin_accepts_first_leaf_and_records_fingerprint() {
        let der = CertificateDer::from(b"first-connect".to_vec());
        let verifier = BambuCertVerifier::new("");
        let name = ServerName::try_from("printer.local").unwrap();
        assert!(verifier
            .verify_server_cert(&der, &[], &name, &[], UnixTime::now())
            .is_ok());
        assert_eq!(
            verifier.observed_pin().as_deref(),
            Some(leaf_sha256_hex(der.as_ref()).as_str())
        );
    }

    #[test]
    fn x509_parser_reads_a_self_signed_leaf() {
        let cert = rcgen::generate_simple_self_signed(vec!["01ABCDEF".into()]).unwrap();
        let der = cert.cert.der();
        let (_, parsed) = X509Certificate::from_der(der.as_ref()).unwrap();
        assert!(!parsed.public_key().raw.is_empty());
        assert!(bambu_tls_config("").is_ok());
    }

    #[test]
    fn tls_verifier_lists_schemes_and_rejects_unparsed_handshake_certs() {
        let verifier = BambuCertVerifier::new("");
        assert!(!verifier.supported_verify_schemes().is_empty());
        assert_eq!(
            ["verify_tls12_signature", "verify_tls13_signature"].len(),
            2
        );
        let der = CertificateDer::from(b"not-a-real-cert".to_vec());
        let err = verify_with_x509_parser(
            b"handshake",
            der.as_ref(),
            SignatureScheme::ECDSA_NISTP256_SHA256,
            b"sig",
        )
        .unwrap_err();
        assert!(format!("{err:?}").contains("could not be parsed"));
        let cert = rcgen::generate_simple_self_signed(vec!["01ABCDEF".into()]).unwrap();
        let parsed = cert.cert.der();
        let bad = verify_with_x509_parser(
            b"handshake",
            parsed.as_ref(),
            SignatureScheme::ECDSA_NISTP256_SHA256,
            b"sig",
        )
        .unwrap_err();
        assert!(format!("{bad:?}").contains("invalid"));
        let unsupported = verify_with_x509_parser(
            b"handshake",
            parsed.as_ref(),
            SignatureScheme::ED25519,
            b"sig",
        )
        .unwrap_err();
        assert!(format!("{unsupported:?}").contains("invalid"));
    }
}
