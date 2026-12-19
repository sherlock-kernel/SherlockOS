//! `sherlockos-android`: the session service of Android phones (ADR 0079). Started by the
//! session; a second one finds the name taken and stops.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use android_link::battery::Battery;
use android_link::calls::CallsPlugin;
use android_link::clipboard::{self, Clipboard};
use android_link::commands::Commands;
use android_link::files::{self, Files};
use android_link::media::Media;
use android_link::messages::Messages;
use android_link::mousepad::{self, Mousepad};
use android_link::notifications::{self, Notifications};
use android_link::players::Players;
use android_link::service::{Config, Plugin};
use android_link::signal::SignalPlugin;
use android_link::telephone::Telephone;
use android_link::{bus, network, vault};
use kdeconnect::identity::{MAX_TCP_PORT, MIN_TCP_PORT, UDP_PORT};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();
    sherlock_ui::i18n::init();
    let session = zbus::block_on(async {
        zbus::connection::Builder::session()?
            .name(bus::NAME)?
            .build()
            .await
    });
    let session = match session {
        Ok(session) => session,
        Err(error) => {
            tracing::info!(%error, "another service holds the name, or no session bus");
            return;
        }
    };
    let vault = match vault::SecretService::session() {
        Ok(vault) => vault,
        Err(error) => {
            tracing::error!(%error, "no session bus for the keyring");
            return;
        }
    };
    // NetworkManager says whether the network is private; without it, the service stays silent.
    let system = zbus::blocking::Connection::system().ok();
    let config = Config {
        udp: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), UDP_PORT),
        tcp_ip: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        tcp_ports: MIN_TCP_PORT..=MAX_TCP_PORT,
        hello_port: UDP_PORT,
        peer_ports: MIN_TCP_PORT..=MAX_TCP_PORT,
        targets: Box::new(|| network::broadcast_targets(UDP_PORT)),
        private: Box::new(move || network::private_now(system.as_ref())),
        name: network::computer_name(),
        device_type: network::device_type(),
        announce_every: Duration::from_secs(60),
        retry_every: Duration::from_secs(10),
    };
    // Every notification of the phone, but the applications muted in phone.conf.
    let settings = desktop_config::config_dir(|key| std::env::var_os(key))
        .map(|dir| dir.join(notifications::SETTINGS));
    let pictures = notifications::pictures_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("sherlockos-android"));
    // What « Téléphone » reads of the phone: its messages and its calls.
    let telephone = Telephone::new(session.clone());
    // What Control Room's page reads beyond the links: the signal, the applications seen.
    let seen = android_link::seen::Shared::default();
    let plugins: Vec<Box<dyn Plugin>> = vec![
        Box::new(
            Notifications::new(session.clone(), settings.clone(), pictures).with_seen(seen.clone()),
        ),
        // The phone's level and charging, in the desktop's « Batteries ».
        Box::new(Battery::new(session.clone())),
        // The phone's music as a player of the session: the bar's card, the media keys.
        Box::new(Media::new(Box::new(|| {
            zbus::block_on(zbus::connection::Builder::session()?.build())
        }))),
        // Files both ways: received into « Téléchargements », sent from the sharing picker.
        Box::new(Files::new(session.clone(), files::Places::session())),
        // The SMS and MMS and the contacts, in « Téléphone ».
        Box::new(Messages::new(session.clone(), telephone.clone()).with_settings(settings.clone())),
        // The calls: a call that rings, « Couper la sonnerie », the calls of the session.
        Box::new(CallsPlugin::new(session.clone(), telephone).with_settings(settings.clone())),
        // The phone's mobile signal, on Control Room's page.
        Box::new(SignalPlugin::new(Some(session.clone()), seen.clone())),
        // The clipboard both ways, through the compositor's shell socket; phone.conf's switch.
        Box::new({
            let (desktop, copied) = clipboard::shell();
            Clipboard::new(settings.clone(), desktop, copied)
        }),
        // The desktop's players on the phone.
        Box::new(Players::new(
            Box::new(|| {
                zbus::block_on(
                    zbus::connection::Builder::session()?
                        .method_timeout(Duration::from_secs(1))
                        .build(),
                )
            }),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            kdeconnect::payload::MIN_PORT..=kdeconnect::payload::MAX_PORT,
        )),
        // The phone as touchpad and keyboard, through the compositor.
        Box::new(Mousepad::new(Box::new(mousepad::Compositor::default()))),
        // The commands the user listed in phone-commands.conf, run from the phone.
        Box::new(Commands::session()),
    ];
    let (events, receiver) = channel();
    if let Err(error) = android_link::serve(
        session,
        config,
        Arc::new(vault),
        events,
        receiver,
        plugins,
        seen,
    ) {
        tracing::error!(%error, "the service could not be served");
    }
}
