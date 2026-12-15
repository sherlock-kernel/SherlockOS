//! Asking polkit before this program does something of its own that deserves a password
//! (lot UX-30): showing a saved Wi-Fi network's password. The session's agent asks, in
//! SherlockOS's sheet (`docs/auth-agent.md`), with the sentence of the action's policy file.
//!
//! This is a courtesy the program pays its user, the way a password manager asks before it
//! shows a password: the service that holds the secret (NetworkManager) has its own policy,
//! and this check does not replace it.

use std::collections::HashMap;

use zbus::Connection;
use zbus::zvariant::Value;

use crate::{Problem, Result};

const SERVICE: &str = "org.freedesktop.PolicyKit1";
const PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
/// `POLKIT_CHECK_AUTHORIZATION_FLAGS_ALLOW_USER_INTERACTION`.
const ALLOW_INTERACTION: u32 = 1;
/// A saved Wi-Fi network's password shown in Control Room (`org.sherlockos.wifi.policy`).
pub const SHOW_WIFI_PASSWORD: &str = "org.sherlockos.wifi.show-password";

/// Whether polkit lets this program do `action`, the user asked by the session's agent when
/// the policy wants a password. `false` when the user gives up, when the password is refused
/// or when no agent can ask; an error when polkit does not answer or does not know the
/// action: the caller then does not do it either.
pub async fn authorized(bus: &Connection, action: &str) -> Result<bool> {
    let name = bus
        .unique_name()
        .ok_or_else(|| Problem::Failed(String::from("no name on the bus")))?;
    let subject = (
        "system-bus-name",
        HashMap::from([("name", Value::from(name.as_str()))]),
    );
    let details: HashMap<&str, &str> = HashMap::new();
    let asked = bus
        .call_method(
            Some(SERVICE),
            PATH,
            Some(AUTHORITY),
            "CheckAuthorization",
            &(subject, action, details, ALLOW_INTERACTION, ""),
        )
        .await;
    match asked {
        Ok(reply) => {
            let (authorized, _challenge, _details): (bool, bool, HashMap<String, String>) =
                reply.body().deserialize()?;
            Ok(authorized)
        }
        // The question was closed.
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.PolicyKit1.Error.Cancelled" =>
        {
            Ok(false)
        }
        Err(error) => Err(Problem::from(error)),
    }
}
