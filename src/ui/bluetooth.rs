//! Bluetooth in the interface: the device sheet, and game sound that follows headphones.

use super::cards::{Card, Id};
use super::overlay::SheetFor;
use super::App;

impl App {
    /// The Bluetooth thread's latest state; sound moves when headphones come or go.
    pub(super) fn bt_update(&mut self) {
        self.bt_st = self.bt.state();
        if self.bt_st.audio != self.sound_to {
            self.sound_to = self.bt_st.audio.clone();
            self.sound_follow();
        }
    }

    /// Sends game sound to the connected headphones (bluez-alsa's `bluealsa` device), or
    /// back to the speakers, reopening it if a game is running.
    fn sound_follow(&mut self) {
        match &self.sound_to {
            Some(mac) => {
                eprintln!("ora: sound to {mac}");
                std::env::set_var("AUDIODEV", format!("bluealsa:DEV={mac},PROFILE=a2dp"));
            }
            None => {
                eprintln!("ora: sound to the speakers");
                std::env::remove_var("AUDIODEV");
            }
        }
        self.sound_reopen();
    }

    /// What can be done to a connected device.
    pub(super) fn bt_sheet(&mut self, mac: &str, name: &str) {
        self.bt_mac = mac.to_string();
        let cards = vec![
            Card::link(Id::BtDisconnect, "Disconnect", ""),
            Card::link(Id::BtForget, "Forget this device", "").danger(),
        ];
        self.sheet_open(SheetFor::Device, name, cards);
    }
}
