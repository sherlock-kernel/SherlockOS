//! The messages Quick Share exchanges, written by hand from Google's protocol buffers
//! (Apache-2.0; the copies NearDrop keeps in `NearbyShare/ProtobufSource`): only the fields this
//! crate reads or writes, with their numbers and types. They are proto2 messages, so every
//! field is optional and written whenever it is set; prost skips the fields not listed here.

#![allow(missing_docs)]

/// Nearby Connections' frames (`location.nearby.connections`, `offline_wire_formats.proto`).
pub mod connections {
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct OfflineFrame {
        #[prost(enumeration = "Version", optional, tag = "1")]
        pub version: Option<i32>,
        #[prost(message, optional, tag = "2")]
        pub v1: Option<V1Frame>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum Version {
        Unknown = 0,
        V1 = 1,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct V1Frame {
        #[prost(enumeration = "FrameType", optional, tag = "1")]
        pub r#type: Option<i32>,
        #[prost(message, optional, tag = "2")]
        pub connection_request: Option<ConnectionRequestFrame>,
        #[prost(message, optional, tag = "3")]
        pub connection_response: Option<ConnectionResponseFrame>,
        #[prost(message, optional, tag = "4")]
        pub payload_transfer: Option<PayloadTransferFrame>,
        #[prost(message, optional, tag = "6")]
        pub keep_alive: Option<KeepAliveFrame>,
        #[prost(message, optional, tag = "7")]
        pub disconnection: Option<DisconnectionFrame>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum FrameType {
        Unknown = 0,
        ConnectionRequest = 1,
        ConnectionResponse = 2,
        PayloadTransfer = 3,
        BandwidthUpgradeNegotiation = 4,
        KeepAlive = 5,
        Disconnection = 6,
        PairedKeyEncryption = 7,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct ConnectionRequestFrame {
        #[prost(string, optional, tag = "1")]
        pub endpoint_id: Option<String>,
        #[prost(string, optional, tag = "2")]
        pub endpoint_name: Option<String>,
        #[prost(bytes = "vec", optional, tag = "3")]
        pub handshake_data: Option<Vec<u8>>,
        #[prost(int32, optional, tag = "4")]
        pub nonce: Option<i32>,
        #[prost(enumeration = "Medium", repeated, packed = "false", tag = "5")]
        pub mediums: Vec<i32>,
        #[prost(bytes = "vec", optional, tag = "6")]
        pub endpoint_info: Option<Vec<u8>>,
        #[prost(int32, optional, tag = "8")]
        pub keep_alive_interval_millis: Option<i32>,
        #[prost(int32, optional, tag = "9")]
        pub keep_alive_timeout_millis: Option<i32>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum Medium {
        Unknown = 0,
        Mdns = 1,
        Bluetooth = 2,
        WifiHotspot = 3,
        Ble = 4,
        WifiLan = 5,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct ConnectionResponseFrame {
        #[prost(int32, optional, tag = "1")]
        pub status: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub handshake_data: Option<Vec<u8>>,
        #[prost(enumeration = "ResponseStatus", optional, tag = "3")]
        pub response: Option<i32>,
        #[prost(message, optional, tag = "4")]
        pub os_info: Option<OsInfo>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum ResponseStatus {
        Unknown = 0,
        Accept = 1,
        Reject = 2,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct OsInfo {
        #[prost(enumeration = "OsType", optional, tag = "1")]
        pub r#type: Option<i32>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum OsType {
        Unknown = 0,
        Android = 1,
        ChromeOs = 2,
        Windows = 3,
        Apple = 4,
        Linux = 100,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct PayloadTransferFrame {
        #[prost(enumeration = "PacketType", optional, tag = "1")]
        pub packet_type: Option<i32>,
        #[prost(message, optional, tag = "2")]
        pub payload_header: Option<PayloadHeader>,
        #[prost(message, optional, tag = "3")]
        pub payload_chunk: Option<PayloadChunk>,
        #[prost(message, optional, tag = "4")]
        pub control_message: Option<ControlMessage>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum PacketType {
        Unknown = 0,
        Data = 1,
        Control = 2,
        PayloadAck = 3,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct PayloadHeader {
        #[prost(int64, optional, tag = "1")]
        pub id: Option<i64>,
        #[prost(enumeration = "PayloadType", optional, tag = "2")]
        pub r#type: Option<i32>,
        #[prost(int64, optional, tag = "3")]
        pub total_size: Option<i64>,
        #[prost(bool, optional, tag = "4")]
        pub is_sensitive: Option<bool>,
        #[prost(string, optional, tag = "5")]
        pub file_name: Option<String>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum PayloadType {
        Unknown = 0,
        Bytes = 1,
        File = 2,
        Stream = 3,
    }

    /// `PayloadChunk.flags`: the last chunk of a payload, which has no body.
    pub const LAST_CHUNK: i32 = 0x1;

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct PayloadChunk {
        #[prost(int32, optional, tag = "1")]
        pub flags: Option<i32>,
        #[prost(int64, optional, tag = "2")]
        pub offset: Option<i64>,
        #[prost(bytes = "vec", optional, tag = "3")]
        pub body: Option<Vec<u8>>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct ControlMessage {
        #[prost(enumeration = "EventType", optional, tag = "1")]
        pub event: Option<i32>,
        #[prost(int64, optional, tag = "2")]
        pub offset: Option<i64>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum EventType {
        Unknown = 0,
        PayloadError = 1,
        PayloadCanceled = 2,
        PayloadReceivedAck = 3,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct KeepAliveFrame {
        #[prost(bool, optional, tag = "1")]
        pub ack: Option<bool>,
        #[prost(uint32, optional, tag = "2")]
        pub seq_num: Option<u32>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct DisconnectionFrame {
        #[prost(bool, optional, tag = "1")]
        pub request_safe_to_disconnect: Option<bool>,
        #[prost(bool, optional, tag = "2")]
        pub ack_safe_to_disconnect: Option<bool>,
    }
}

/// UKEY2's messages (`securegcm`, `ukey.proto`).
pub mod ukey {
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Ukey2Message {
        #[prost(enumeration = "MessageType", optional, tag = "1")]
        pub message_type: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub message_data: Option<Vec<u8>>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum MessageType {
        UnknownDoNotUse = 0,
        Alert = 1,
        ClientInit = 2,
        ServerInit = 3,
        ClientFinish = 4,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Ukey2Alert {
        #[prost(enumeration = "AlertType", optional, tag = "1")]
        pub r#type: Option<i32>,
        #[prost(string, optional, tag = "2")]
        pub error_message: Option<String>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum AlertType {
        Unknown = 0,
        BadMessage = 1,
        BadMessageType = 2,
        IncorrectMessage = 3,
        BadMessageData = 4,
        BadVersion = 100,
        BadRandom = 101,
        BadHandshakeCipher = 102,
        BadNextProtocol = 103,
        BadPublicKey = 104,
        InternalError = 200,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum HandshakeCipher {
        Reserved = 0,
        P256Sha512 = 100,
        Curve25519Sha512 = 200,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Ukey2ClientInit {
        #[prost(int32, optional, tag = "1")]
        pub version: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub random: Option<Vec<u8>>,
        #[prost(message, repeated, tag = "3")]
        pub cipher_commitments: Vec<CipherCommitment>,
        #[prost(string, optional, tag = "4")]
        pub next_protocol: Option<String>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct CipherCommitment {
        #[prost(enumeration = "HandshakeCipher", optional, tag = "1")]
        pub handshake_cipher: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub commitment: Option<Vec<u8>>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Ukey2ServerInit {
        #[prost(int32, optional, tag = "1")]
        pub version: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub random: Option<Vec<u8>>,
        #[prost(enumeration = "HandshakeCipher", optional, tag = "3")]
        pub handshake_cipher: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "4")]
        pub public_key: Option<Vec<u8>>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Ukey2ClientFinished {
        #[prost(bytes = "vec", optional, tag = "1")]
        pub public_key: Option<Vec<u8>>,
    }
}

/// SecureMessage and the public keys (`securemessage`, `securemessage.proto`), with the
/// metadata and the device-to-device message (`securegcm`).
pub mod secure {
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct SecureMessage {
        #[prost(bytes = "vec", optional, tag = "1")]
        pub header_and_body: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub signature: Option<Vec<u8>>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum SigScheme {
        Unknown = 0,
        HmacSha256 = 1,
        EcdsaP256Sha256 = 2,
        Rsa2048Sha256 = 3,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum EncScheme {
        Unknown = 0,
        None = 1,
        Aes256Cbc = 2,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Header {
        #[prost(enumeration = "SigScheme", optional, tag = "1")]
        pub signature_scheme: Option<i32>,
        #[prost(enumeration = "EncScheme", optional, tag = "2")]
        pub encryption_scheme: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "3")]
        pub verification_key_id: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "4")]
        pub decryption_key_id: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "5")]
        pub iv: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "6")]
        pub public_metadata: Option<Vec<u8>>,
        #[prost(uint32, optional, tag = "7")]
        pub associated_data_length: Option<u32>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct HeaderAndBody {
        #[prost(message, optional, tag = "1")]
        pub header: Option<Header>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub body: Option<Vec<u8>>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum PublicKeyType {
        Unknown = 0,
        EcP256 = 1,
        Rsa2048 = 2,
        Dh2048Modp = 3,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct GenericPublicKey {
        #[prost(enumeration = "PublicKeyType", optional, tag = "1")]
        pub r#type: Option<i32>,
        #[prost(message, optional, tag = "2")]
        pub ec_p256_public_key: Option<EcP256PublicKey>,
    }

    /// The point's coordinates, big-endian two's complement: 33 bytes when the high bit is set.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct EcP256PublicKey {
        #[prost(bytes = "vec", optional, tag = "1")]
        pub x: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub y: Option<Vec<u8>>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct GcmMetadata {
        #[prost(enumeration = "GcmType", optional, tag = "1")]
        pub r#type: Option<i32>,
        #[prost(int32, optional, tag = "2")]
        pub version: Option<i32>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum GcmType {
        Enrollment = 0,
        DeviceToDeviceMessage = 13,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct DeviceToDeviceMessage {
        #[prost(bytes = "vec", optional, tag = "1")]
        pub message: Option<Vec<u8>>,
        #[prost(int32, optional, tag = "2")]
        pub sequence_number: Option<i32>,
    }
}

/// Quick Share's own frames (`sharing.nearby`, `wire_format.proto`), carried in bytes payloads.
pub mod sharing {
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Frame {
        #[prost(enumeration = "Version", optional, tag = "1")]
        pub version: Option<i32>,
        #[prost(message, optional, tag = "2")]
        pub v1: Option<V1Frame>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum Version {
        Unknown = 0,
        V1 = 1,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct V1Frame {
        #[prost(enumeration = "FrameType", optional, tag = "1")]
        pub r#type: Option<i32>,
        #[prost(message, optional, tag = "2")]
        pub introduction: Option<IntroductionFrame>,
        #[prost(message, optional, tag = "3")]
        pub connection_response: Option<ConnectionResponseFrame>,
        #[prost(message, optional, tag = "4")]
        pub paired_key_encryption: Option<PairedKeyEncryptionFrame>,
        #[prost(message, optional, tag = "5")]
        pub paired_key_result: Option<PairedKeyResultFrame>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum FrameType {
        Unknown = 0,
        Introduction = 1,
        Response = 2,
        PairedKeyEncryption = 3,
        PairedKeyResult = 4,
        CertificateInfo = 5,
        Cancel = 6,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct IntroductionFrame {
        #[prost(message, repeated, tag = "1")]
        pub file_metadata: Vec<FileMetadata>,
        #[prost(message, repeated, tag = "2")]
        pub text_metadata: Vec<TextMetadata>,
        #[prost(string, optional, tag = "3")]
        pub required_package: Option<String>,
        /// `WifiCredentialsMetadata`, only counted: a network's password is not taken.
        #[prost(bytes = "vec", repeated, tag = "4")]
        pub wifi_credentials_metadata: Vec<Vec<u8>>,
        /// `AppMetadata`, only counted: an application is not installed from a phone.
        #[prost(bytes = "vec", repeated, tag = "5")]
        pub app_metadata: Vec<Vec<u8>>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct FileMetadata {
        #[prost(string, optional, tag = "1")]
        pub name: Option<String>,
        #[prost(enumeration = "FileType", optional, tag = "2")]
        pub r#type: Option<i32>,
        #[prost(int64, optional, tag = "3")]
        pub payload_id: Option<i64>,
        #[prost(int64, optional, tag = "4")]
        pub size: Option<i64>,
        #[prost(string, optional, tag = "5")]
        pub mime_type: Option<String>,
        #[prost(int64, optional, tag = "6")]
        pub id: Option<i64>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum FileType {
        Unknown = 0,
        Image = 1,
        Video = 2,
        AndroidApp = 3,
        Audio = 4,
        Document = 5,
        ContactCard = 6,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct TextMetadata {
        #[prost(string, optional, tag = "2")]
        pub text_title: Option<String>,
        #[prost(enumeration = "TextType", optional, tag = "3")]
        pub r#type: Option<i32>,
        #[prost(int64, optional, tag = "4")]
        pub payload_id: Option<i64>,
        #[prost(int64, optional, tag = "5")]
        pub size: Option<i64>,
        #[prost(int64, optional, tag = "6")]
        pub id: Option<i64>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum TextType {
        Unknown = 0,
        Text = 1,
        Url = 2,
        Address = 3,
        PhoneNumber = 4,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct ConnectionResponseFrame {
        #[prost(enumeration = "Status", optional, tag = "1")]
        pub status: Option<i32>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum Status {
        Unknown = 0,
        Accept = 1,
        Reject = 2,
        NotEnoughSpace = 3,
        UnsupportedAttachmentType = 4,
        TimedOut = 5,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct PairedKeyEncryptionFrame {
        #[prost(bytes = "vec", optional, tag = "1")]
        pub signed_data: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "2")]
        pub secret_id_hash: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "3")]
        pub optional_signed_data: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "4")]
        pub qr_code_handshake_data: Option<Vec<u8>>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct PairedKeyResultFrame {
        #[prost(enumeration = "PairedKeyStatus", optional, tag = "1")]
        pub status: Option<i32>,
        #[prost(enumeration = "OsType", optional, tag = "2")]
        pub os_type: Option<i32>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum PairedKeyStatus {
        Unknown = 0,
        Success = 1,
        Fail = 2,
        Unable = 3,
    }

    /// `location.nearby.proto.sharing.OSType` (`sharing_enums.proto`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
    #[repr(i32)]
    pub enum OsType {
        Unknown = 0,
        Android = 1,
        ChromeOs = 2,
        Ios = 3,
        Windows = 4,
        MacOs = 5,
    }
}
