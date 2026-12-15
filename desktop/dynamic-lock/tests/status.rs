//! The state on a private session bus: read by its property, its change announced, and a second
//! service that finds the first.

#[cfg(test)]
mod common;

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use dynamic_lock::presence::State;
    use dynamic_lock::status;

    use crate::common::Bus;

    fn read(bus: &Bus) -> String {
        let client = bus.connect_blocking();
        let proxy = zbus::blocking::Proxy::new(
            &client,
            status::NAME,
            status::PATH,
            status::INTERFACE,
        )
        .unwrap();
        proxy.get_property::<String>("State").unwrap()
    }

    #[test]
    fn the_state_is_read_and_a_second_service_stops() {
        let bus = Bus::start("status");
        let first = bus.connect_blocking();
        assert!(status::serve(&first, State::Off).unwrap());
        assert_eq!(read(&bus), "off");
        status::show(&first, State::Near).unwrap();
        assert_eq!(read(&bus), "near");
        status::show(&first, State::Near).unwrap();
        let second = bus.connect_blocking();
        assert!(!status::serve(&second, State::Off).unwrap());
        assert_eq!(read(&bus), "near");
    }
}
