//! TLS between two devices, both showing a self-signed certificate (KDE Connect's model): no
//! authority, the peer is who its certificate's pin says.
//!
//! - The certificate shown must be one only, and its common name must be the device id the
//!   peer gave in clear before TLS (`Expected::device_id`): a device cannot present another's
//!   certificate under its own id, nor its own under another's.
//! - A paired device must show the very certificate pinned at the pairing
//!   (`Expected::pinned`), byte for byte; any other ends the handshake.
//! - A device not paired yet is let through with any certificate that names it: that is how a
//!   pairing starts, and nothing but the pairing is done with it (`link`, the daemon).
//! - The handshake's signatures are checked with the peer's key as usual, so the peer holds
//!   the private key of the certificate it shows.
//!
//! TLS 1.2 and 1.3 on aws-lc-rs, as sherlockd's (ADR 0075); no SNI (the peers have no names).

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    ClientConfig, DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme,
};

use crate::cert::Own;

/// What the peer's certificate must be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    /// The device id the peer gave: its certificate's common name.
    pub device_id: String,
    /// The certificate pinned at the pairing, DER; `None` for a device not paired.
    pub pinned: Option<Vec<u8>>,
}

#[derive(Debug)]
struct PinVerifier {
    expected: Expected,
    algorithms: WebPkiSupportedAlgorithms,
}

impl PinVerifier {
    fn check(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
    ) -> Result<(), rustls::Error> {
        let refuse = |why: &str| rustls::Error::General(why.to_owned());
        if !intermediates.is_empty() {
            return Err(refuse("a chain where one certificate was expected"));
        }
        if let Some(pinned) = &self.expected.pinned
            && pinned.as_slice() != end_entity.as_ref()
        {
            return Err(refuse("not the certificate pinned at the pairing"));
        }
        let fields =
            crate::der::fields(end_entity).ok_or_else(|| refuse("an unreadable certificate"))?;
        if fields.common_name.as_deref() != Some(self.expected.device_id.as_str()) {
            return Err(refuse("a certificate that does not name the device"));
        }
        Ok(())
    }
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        self.check(end_entity, intermediates)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

impl ClientCertVerifier for PinVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        self.check(end_entity, intermediates)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

fn verifier(provider: &CryptoProvider, expected: Expected) -> Arc<PinVerifier> {
    Arc::new(PinVerifier {
        expected,
        algorithms: provider.signature_verification_algorithms,
    })
}

/// The configuration when this computer is TLS's server: on a link we opened over TCP (KDE
/// Connect inverts the roles), and when a device fetches a file we offer.
pub fn server(own: &Own, expected: Expected) -> Result<Arc<ServerConfig>, rustls::Error> {
    let provider = provider();
    let config = ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?
        .with_client_cert_verifier(verifier(&provider, expected))
        .with_single_cert(own.chain(), own.private_key())?;
    Ok(Arc::new(config))
}

/// The configuration when this computer is TLS's client: on a link a device opened, and when
/// we fetch a file it offers.
pub fn client(own: &Own, expected: Expected) -> Result<Arc<ClientConfig>, rustls::Error> {
    let provider = provider();
    let mut config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier(&provider, expected))
        .with_client_auth_cert(own.chain(), own.private_key())?;
    config.enable_sni = false;
    Ok(Arc::new(config))
}

/// The name given to rustls: never sent (no SNI), never checked (`PinVerifier`).
pub fn server_name() -> ServerName<'static> {
    ServerName::IpAddress(std::net::Ipv4Addr::UNSPECIFIED.into())
}

/// Checks that a key and its certificate go together (a server built with them).
pub fn check_own(own: &Own) -> Result<(), rustls::Error> {
    let id = own.device_id().unwrap_or_default();
    server(
        own,
        Expected {
            device_id: id,
            pinned: None,
        },
    )
    .map(|_| ())
}
