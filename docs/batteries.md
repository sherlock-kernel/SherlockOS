# The devices' batteries

Every device's battery in one list, as iOS's « Batteries » widget and Windows 11's Bluetooth
devices show them: the phone, earbuds and headsets (AirPods as left, right and case), mice,
keyboards, controllers and pens, with their charging. The lots are PH-01 to PH-05 in
`ROADMAP.md` (« Peripherals and their batteries »).

## The source (lot PH-01)

`system_services::batteries` reads every source and gives one list (`read`), and one stream of
changes to read it again (`changes`). The bar, its notifications and Control Room use it.

| Source | Bus | What it gives |
| --- | --- | --- |
| UPower | system | Every device it lists that is not a power supply of the computer: the mice, keyboards, controllers and pens the kernel reads (Logitech's receivers through `hid-logitech-hidpp`, Sony's and Microsoft's controllers, Wacom's pens), and BlueZ's batteries. `Type` gives the kind, `Percentage` the level, `State` 1 or 5 the charging, `NativePath` or `Serial` the Bluetooth address |
| BlueZ | system | Each connected device: its name (`Alias`, the one the user gave), its kind (`Icon`), its path, and its level when it has `org.bluez.Battery1` (HFP's indicator, the Battery Service over LE) |
| The earbuds' service | session | `org.sherlockos.Earbuds.Devices()` (ADR 0073): the left and right earbuds and the case of AirPods or Fast Pair earbuds, each with its charging |
| Other programs | session | Any name under `org.sherlockos.BatterySource.` serving `org.sherlockos.BatterySource1` (below): the phones |

**One entry per device.** Entries of the same Bluetooth address are one device: its name is
BlueZ's, its levels the richest source's (the earbuds' service, then another program's, then
UPower, then BlueZ), its kind the first known (earbuds win over headphones). A device no source
gives a level of is not listed. A level above 100 or an unknown part is dropped; at most 64
UPower devices, 16 sources and 16 devices a source, 4 levels a device are read. The list is
sorted by kind (phone, tablet, earbuds, headphones, headset, speaker, watch, mouse, keyboard,
touchpad, controller, pen, remote, computer, other), then by name.

**What is not read.** The computer's own batteries and mains (the bar's battery shows them).
Logitech's HID++ is read by the kernel's `hid-logitech-hidpp` and reaches UPower; nothing of it is
spoken here. A device seen only by a scan, not connected, has no level.

## For the programs that know a phone's level

Phone Link (PL-*, the iPhone over HFP's `battchg` indicator or the Battery Service) and KDE
Connect's bridge (AN-*, an Android phone) give their phone's level through this interface. With
it, the phone shows in the bar's « Batteries », its notifications and Control Room, merged with
BlueZ's view of the same phone when the address is given.

**The interface**, on the session bus:

- the name `org.sherlockos.BatterySource.<Program>`, `<Program>` in letters and digits
  (`PhoneLink`, `KdeConnect`);
- the object `/org/sherlockos/BatterySource`, the interface `org.sherlockos.BatterySource1`:

| Member | Signature | What |
| --- | --- | --- |
| `Devices()` | `a(sssa(syb)a{sv})` | One item per device: its id among the program's (stable), its name, its kind (`phone`, `tablet`, `watch`, `earbuds`, `headphones`, `headset`, `speaker`, `mouse`, `keyboard`, `touchpad`, `gamepad`, `pen`, `remote`, `computer`, `other`), its levels (part `main`, `left`, `right` or `case`; percent 0 to 100; charging), and more: `address` (`s`), its Bluetooth address, `AA:BB:CC:DD:EE:FF` |
| `Changed()` | signal | At each change of `Devices()`; the readers call it again |

A device the program no longer knows (the phone gone) is left out of `Devices()`; a program that
ends takes its devices with it (its name leaves the bus).

**In Rust**, the crate does it (`system_services::batteries::Source`):

```rust
use system_services::batteries::{Given, Kind, Level, Part, Source};

let source = Source::default();
source.serve(&session, "PhoneLink").await?;
// At each change of the phone's level:
source
    .set(&session, vec![Given {
        id: String::from("iphone"),
        name: String::from("iPhone"),
        kind: Kind::Phone,
        levels: vec![Level { part: Part::Main, percent: 64, charging: true }],
        address: Some(String::from("11:22:33:44:55:66")),
    }])
    .await?;
```

`set` sends `Changed` only when the devices differ. `busctl --user call
org.sherlockos.BatterySource.PhoneLink /org/sherlockos/BatterySource
org.sherlockos.BatterySource1 Devices` shows what a program gives.

<<<<<<< HEAD
## In the bar (lot PH-02)

The earbuds' battery of EB-10 grows into the devices' (`docs/bar.md`, « The earbuds' battery »):
its popup lists every device, and without earbuds the device with the lowest level shows in
their place. `sherlock_ui::earbuds::devices` draws the list, for Control Room too.

=======
>>>>>>> origin/main
## Tests

`system_services::batteries`: addresses read from a BlueZ path, a kernel supply and an address;
UPower's peripherals kept, the computer's battery, its mains, a device not present and a level
above 100 left out; one device from BlueZ, the earbuds' service, a source and UPower merged with
BlueZ's name and the earbuds' levels; a phone's source given with its address one entry with
BlueZ's; the kinds' words. `tests/batteries.rs`, a fake UPower, BlueZ, earbuds' service and a
phone's source on a private bus: the iPhone, the AirPods' three parts and the mouse, in this
order, not the computer's battery; the phone charging heard through `changes`, read again.

**Not tried for real.** Against the real UPower with a Logitech mouse, a controller and a pen;
the levels BlueZ gives an iPhone and an Android phone over HFP.
