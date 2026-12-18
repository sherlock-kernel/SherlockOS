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
spoken here. Speaking HID++ ourselves (lot PH-04e) was weighed and left: the kernel
already covers Unifying and Bolt receivers, Logitech's Bluetooth mice give BlueZ their level, and
`hidraw` would need a udev rule for the user. A device seen only by a scan, not connected, has no level.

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

## In the bar (lot PH-02)

The earbuds' battery of EB-10 grows into the devices' (`docs/bar.md`, « The earbuds' battery »):
its popup lists every device, and without earbuds the device with the lowest level shows in
their place. `sherlock_ui::earbuds::devices` draws the list, for Control Room too.

## A battery running low, and Control Room (lot PH-03)

**The notification.** The bar warns once when a device's battery goes to 20 % or under, and once
more at 10 %, as iOS does: « MX Master 3 : batterie faible », « Il reste 18 %. », or for an
earbud « Gauche : il reste 18 %. ». Never while it charges, never for an earbuds' case. Charging,
or going back above 25 %, makes the device warned of again; a device that leaves and comes back
too. At the session's start, a device already under 10 % gets one warning, not two
(`app::batteries::Warned`). « Prévenir quand un appareil est presque vide »
(`LowBatteryWarning` in `bar.conf`, on by default) turns it off.

**Control Room › Bluetooth.** A « Batteries » card under the adapter's switch: every device's
line, as in the bar's popup (`sherlock_ui::earbuds::devices`), or « Aucun appareil connecté ne
donne le niveau de sa batterie. », then the switch, found by the search. The page reads the list
when it opens and at each change of a source.

## Each device's icon (lot PH-04b)

The bar's control centre (« Mes appareils », « Autres appareils »), Control Room › Bluetooth and
the « Batteries » lists draw each device with its kind's icon, as Windows 11 and macOS do:
earbuds, headphones, a headset (headphones with a microphone's boom), a speaker, a watch, a
mouse, a keyboard, a phone, a controller, a computer; Bluetooth's own mark otherwise.
`system_services::bluetooth::Kind` starts from BlueZ's `Icon` and makes it precise where BlueZ is
vague (`Kind::refined`):

| What BlueZ gives | Kind |
| --- | --- |
| `Modalias` of Apple's AirPods (`bluetooth:v004Cp2002`, `200F`, `2013`, `2019`, `201B`, `200E`, `2014`, `2024`, `2027`) | earbuds (AirPods Max stay headphones) |
| LE `Appearance` `0x0941`, `0x0942`, `0x0943`/`0x0944` (Bluetooth SIG, wearable audio) | earbuds, headset, headphones |
| LE `Appearance` of category `0x021` (audio sink), `0x003` (watch) | speaker, watch |
| `Class` major 4 minor 5 (loudspeaker), major 7 minor 1 (wristwatch) | speaker, watch: BlueZ gives `audio-card` or no icon |
| `Icon` `audio-headset`, `audio-headphones`, `audio-card`, `input-mouse`, `input-keyboard`, `input-gaming`, `input-tablet`, `phone`, `computer` | headset, headphones, speaker, mouse, keyboard, controller, pen, phone, computer |

Earbuds the earbuds' service talks to (Fast Pair's among them) are earbuds whatever BlueZ calls
them. The batteries' list takes the same kind (`batteries::Kind::of_bluetooth`), and one glyph
per kind (`sherlock_ui::earbuds::glyph_of`) serves the bar, its popup and Control Room.

Tests: `bluetooth`: AirPods by their product, AirPods Max kept headphones, the appearances and
classes of earbuds, headphones, a speaker and a watch, a mouse left alone. Captures:
`control-room-bluetooth-earbuds-wide-dark` (earbuds, a speaker), `bluetooth-devices`.
## A headset's codec and profile (lot PH-04c)

A connected headset's line, in the bar's control centre and in Control Room › Bluetooth, says how
sound goes to it, as macOS's Bluetooth menu does with ⌥: « Connecté · 80 % · Haute qualité
(AAC) »; « Appel (mSBC) » while an application uses its microphone; « LE Audio (LC3) » over LE
Audio. `system_services::audio::links` reads PipeWire's nodes in `pactl list sinks` and
`pactl list sources`: `api.bluez5.address`, `api.bluez5.profile` (`a2dp-*` listening,
`headset-*`/`hfp-*`/`hsp-*` a call, `bap-*` LE Audio) and `api.bluez5.codec` (`sbc`, `sbc_xq`,
`aac`, `aptx`, `aptx_hd`, `aptx_ll`, `ldac`, `lc3plus_h3`, `opus*`, `lc3`, `msbc`, `cvsd`,
`lc3_swb`; an unknown codec shows the profile alone). One link per address, monitors left out,
16 at most. The bar reads them when its panel opens and at each change `pactl subscribe` gives
of the sound devices; Control Room while its Bluetooth page is open, the same way.

**The switch to the call profile** is WirePlumber's (`bluetooth.autoswitch-to-headset-profile`,
true by default): an application that records switches a Bluetooth headset to HFP, and back to
A2DP once it stops. SherlockOS keeps it off at run time while the computer has a microphone of
its own and « Micro pour les appels » (Control Room › Son) is « Micro de l'ordinateur », the
default: calls then keep the headset in listening quality (lot EB-06, `docs/earbuds.md`). With
« Micro des écouteurs », or without a microphone of the computer, WirePlumber switches: the
headset's line says « Appel (mSBC) » for as long as the microphone is used, then « Haute qualité
(AAC) » again.

Tests: `audio`: a sink in AAC, a call's sink and source in mSBC as one link, LE Audio in LC3, an
unknown codec, a profile `off` and a monitor left out, the bound; the link of a BlueZ path. The
bar: a headset's line in AAC, mSBC, LE Audio, and nothing once disconnected. Control Room's
scenario `captures_of_the_bluetooth_page`: « Haute qualité (AAC) » in
`control-room-bluetooth-batteries-wide-dark`, then « Appel (mSBC) ».

**Not tried for real.** The words PipeWire 1.4 gives AirPods and a Sony headset in A2DP and HFP,
and how soon `pactl subscribe` tells of the switch.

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

PH-03: `app::batteries`: warned at 20 then 10 once each, again after charging, after leaving and
coming back, one warning at the start under 10; an earbud by its side, never the case.
`dock-config`: `LowBatteryWarning` read and written. Control Room's scenario
`captures_of_the_bluetooth_page`: `control-room-bluetooth-batteries-wide-dark`, the three devices
listed.

## The owner's test steps

1. Connect the AirPods and a Bluetooth or Logitech mouse. Hover the earbuds' level in the bar:
   « Batteries » lists the AirPods (« G », « D », « Boîtier ») and the mouse.
2. Disconnect the AirPods: the mouse's glyph and level take their place in the bar.
3. Control Room › Bluetooth: the same list in « Batteries ».
4. Let the mouse go under 20 %: one notification; under 10 %: one more. Charge it: none.
5. Switch off « Prévenir quand un appareil est presque vide »: no more notifications.
6. Once Phone Link or KDE Connect gives the phone's level, the phone is the first line.
7. PH-04b: the AirPods, a mouse, a speaker and a watch each show their own icon in the bar's
   Bluetooth list, Control Room › Bluetooth and « Batteries ».
8. PH-04c: with the AirPods connected, the bar's Bluetooth list says « Connecté · … · Haute
   qualité (AAC) ». Control Room › Son › « Micro pour les appels » : « Micro des écouteurs »;
   start a call or `pw-record /dev/null` from the AirPods' microphone: the line says « Appel
   (mSBC) » within a second or two, and « Haute qualité (AAC) » again once it stops.
