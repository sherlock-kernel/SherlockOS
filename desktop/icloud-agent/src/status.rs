//! What the service says of the account on the bus (`org.sherlockos.ICloud1`): plain data,
//! nothing secret. The Apple ID is shown to the user it belongs to; it is never logged.

/// Where the account stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// No account.
    #[default]
    SignedOut,
    /// A sign-in or a code is being checked with Apple.
    SigningIn,
    /// The password was right; the code of a trusted device or of a text message is awaited.
    NeedsCode,
    /// Signed in; iCloud Drive and Photos can be used.
    Ready,
    /// Signed in, Apple out of reach: what is kept stays usable.
    Offline,
    /// The kept session cannot be renewed: the password is asked again (no code).
    NeedsPassword,
    /// Signed in but iCloud refuses its data: ADP, the web access off, new terms, or Apple
    /// refusing for a while. `Status::error` says which.
    Blocked,
    /// ADP's approval was asked on the trusted devices and is awaited (lot IC-10): the service
    /// polls Apple until the user approves, or gives up (`adp-denied`).
    Approving,
}

impl State {
    pub fn id(self) -> &'static str {
        match self {
            Self::SignedOut => "signed-out",
            Self::SigningIn => "signing-in",
            Self::NeedsCode => "needs-code",
            Self::Ready => "ready",
            Self::Offline => "offline",
            Self::NeedsPassword => "needs-password",
            Self::Blocked => "blocked",
            Self::Approving => "approving",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "signed-out" => Self::SignedOut,
            "signing-in" => Self::SigningIn,
            "needs-code" => Self::NeedsCode,
            "ready" => Self::Ready,
            "offline" => Self::Offline,
            "needs-password" => Self::NeedsPassword,
            "blocked" => Self::Blocked,
            "approving" => Self::Approving,
            _ => return None,
        })
    }
}

/// The service's status.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub state: State,
    /// The Apple ID, in lower case; empty when signed out.
    pub apple_id: String,
    /// The account's name, cleaned.
    pub name: String,
    /// The last error's identifier (`icloud::Error::id`), empty when none.
    pub error: String,
    /// The phone numbers a code can be sent to, as Apple hides them.
    pub phones: Vec<(u32, String)>,
    /// Where the awaited code was sent: `device`, `sms:<id>`, or empty.
    pub code_sent: String,
    pub drive: bool,
    pub photos: bool,
    /// Nothing is asked to Apple before this time (seconds since the epoch), 0 when free.
    pub paused_until: u64,
    /// The session is in the keyring; false when the keyring is missing or locked.
    pub kept: bool,
}
