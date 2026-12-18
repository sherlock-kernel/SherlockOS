//! The LE advertisement that makes an iPhone offer its ANCS to this computer (ADR 0078): a
//! connectable advertisement that solicits ANCS's service, registered with BlueZ while no ANCS
//! link is up and notifications are on.

use zbus::Connection;
use zbus::zvariant::ObjectPath;

use crate::ancs;

/// Where BlueZ reads it, on the system bus.
pub const PATH: &str = "/org/sherlockos/phone/advertisement";

/// `org.bluez.LEAdvertisement1`.
pub struct Advertisement;

#[zbus::interface(name = "org.bluez.LEAdvertisement1")]
impl Advertisement {
    /// BlueZ dropped it: registered again at the next look.
    fn release(&self) {
        tracing::info!("BlueZ released the advertisement");
    }

    #[zbus(property(emits_changed_signal = "const"), name = "Type")]
    fn kind(&self) -> String {
        "peripheral".to_owned()
    }

    #[zbus(property(emits_changed_signal = "const"), name = "SolicitUUIDs")]
    fn solicit_uuids(&self) -> Vec<String> {
        vec![ancs::SERVICE.to_owned()]
    }

    /// The adapter's name, as the iPhone lists the computer.
    #[zbus(property(emits_changed_signal = "const"), name = "Includes")]
    fn includes(&self) -> Vec<String> {
        vec!["local-name".to_owned()]
    }

    #[zbus(property(emits_changed_signal = "const"), name = "Discoverable")]
    fn discoverable(&self) -> bool {
        true
    }
}

/// Serves the advertisement on `system`, once.
pub async fn serve(system: &Connection) -> zbus::Result<()> {
    system.object_server().at(PATH, Advertisement).await?;
    Ok(())
}

/// Registers it with the adapter at `adapter`.
pub async fn register(system: &Connection, adapter: &str) -> zbus::Result<()> {
    let options: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::new();
    system
        .call_method(
            Some(crate::bluez::SERVICE),
            adapter,
            Some(crate::bluez::ADVERTISING),
            "RegisterAdvertisement",
            &(ObjectPath::try_from(PATH)?, options),
        )
        .await?;
    Ok(())
}

/// Withdraws it.
pub async fn unregister(system: &Connection, adapter: &str) -> zbus::Result<()> {
    system
        .call_method(
            Some(crate::bluez::SERVICE),
            adapter,
            Some(crate::bluez::ADVERTISING),
            "UnregisterAdvertisement",
            &(ObjectPath::try_from(PATH)?,),
        )
        .await?;
    Ok(())
}
