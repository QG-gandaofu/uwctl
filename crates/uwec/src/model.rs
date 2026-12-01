//! Identification: which EC is this, and what does it support?

use crate::regs;
use crate::transport::EcTransport;
use crate::Result;

/// Uniwill project numbers with the manufacturer's internal board/series
/// codes (not shop names). `0x740` holds the number as is on most boards and
/// the number × 2 on newer ones, so both spellings are worth checking.
const PROJECTS: &[(u8, &str)] = &[
    (0x01, "GI"),
    (0x02, "GJ"),
    (0x03, "GK"),
    (0x04, "GICN"),
    (0x05, "GJCN"),
    (0x06, "GK5CN_X"),
    (0x07, "GK7CN_S"),
    (0x08, "GK7CPCS_GK5CQ7Z"),
    (0x09, "PF"),
    (0x0A, "GK5CP_4X_5X_6X"),
    (0x0B, "IDP"),
    (0x0C, "IDY_6Y"),
    (0x0D, "IDY_7Y"),
    (0x0E, "PF4MU_PF4MN_PF5MU"),
    (0x0F, "CML_Gaming"),
    (0x10, "GK7NXXR"),
    (0x11, "GM5MU1Y"),
    (0x12, "PH4TRX1"),
    (0x13, "PH4TUX1"),
    (0x14, "PH4TQx1"),
    (0x15, "PH6TRX1"),
    (0x16, "PH6TQxx"),
    (0x17, "PHxAxxx"),
    (0x18, "PHxPxxx"),
];

/// Project numbers whose boards are documented as the GM5TG / Tiger Lake
/// generation that `uwctl` was written for. MechControl-RE reports the
/// Tongfang GM5TG0O (XMG Core 15 M21) as project `0x10` = GK7NXXR.
pub const GM5TG_CODES: [&str; 1] = ["GK7NXXR"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// `0x740`: Uniwill project number.
    pub project_id: u8,
    /// `0x74C`: project number written by the BIOS.
    pub bios_project_id: u8,
    /// `0x7D3`
    pub module_id: u8,
    /// `0x7D2`
    pub gpu_module_id: u8,
    /// `0x454`
    pub ec_version: u8,
    /// `0x47D`
    pub ec_subversion: u8,
    /// `0x456`
    pub system_id: u8,
    /// `0x73C`: ITE keyboard sub-type.
    pub kb_id: u8,
    /// `0x78E`
    pub ec_caps: u8,
    /// `0x49F`
    pub adapter_caps: u8,
    /// `0x751`
    pub fan_mode: u8,
    /// `0x741`
    pub ap_exist: u8,
    /// `0x782`
    pub default_mode: u8,
}

impl Identity {
    /// Read the identification block: 13 register reads.
    pub fn read(t: &mut dyn EcTransport) -> Result<Self> {
        Ok(Self {
            project_id: t.read(regs::PROJECT_ID)?,
            bios_project_id: t.read(regs::BIOS_PROJECT_ID)?,
            module_id: t.read(regs::MODULE_ID)?,
            gpu_module_id: t.read(regs::GPU_MODULE_ID)?,
            ec_version: t.read(regs::EC_VERSION)?,
            ec_subversion: t.read(regs::EC_SUBVERSION)?,
            system_id: t.read(regs::SYSTEM_ID)?,
            kb_id: t.read(regs::KB_ID)?,
            ec_caps: t.read(regs::EC_CAPS)?,
            adapter_caps: t.read(regs::ADAPTER_CAPS)?,
            fan_mode: t.read(regs::FAN_MODE)?,
            ap_exist: t.read(regs::AP_EXIST)?,
            default_mode: t.read(regs::DEFAULT_MODE)?,
        })
    }

    /// Fan curves live in EC RAM and can be replaced (`0x78E` bit 6).
    #[must_use]
    pub fn ramfan_1p5(&self) -> bool {
        self.ec_caps & regs::EC_CAPS_BIT_RAMFAN != 0
    }

    /// `0x78E` bit 4.
    #[must_use]
    pub fn lightbar(&self) -> bool {
        self.ec_caps & regs::EC_CAPS_BIT_LIGHTBAR != 0
    }

    /// `0x49F` bit 1: the Turbo mode exists on this board.
    #[must_use]
    pub fn turbo_supported(&self) -> bool {
        self.adapter_caps & regs::ADAPTER_CAPS_BIT_TURBO != 0
    }

    /// `0x741` bit 0: the EC currently sees a control application.
    #[must_use]
    pub fn control_app_present(&self) -> bool {
        self.ap_exist & regs::AP_EXIST_BIT_PRESENT != 0
    }

    /// Internal code for the raw project number, if it is a known one.
    #[must_use]
    pub fn project_name(&self) -> Option<&'static str> {
        PROJECTS.iter().find(|(id, _)| *id == self.project_id).map(|(_, name)| *name)
    }

    /// Internal code if the raw number is a known project stored × 2.
    #[must_use]
    pub fn project_name_if_doubled(&self) -> Option<&'static str> {
        if self.project_id % 2 != 0 {
            return None;
        }
        let half = self.project_id / 2;
        PROJECTS.iter().find(|(id, _)| *id == half).map(|(_, name)| *name)
    }

    /// Whether the project is one of the documented GM5TG-generation boards.
    #[must_use]
    pub fn is_gm5tg_family(&self) -> bool {
        let code = self.project_name().or_else(|| self.project_name_if_doubled());
        code.is_some_and(|name| GM5TG_CODES.contains(&name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn ident(project: u8, caps: u8, adapter: u8, ap: u8) -> Identity {
        let mut t = MockTransport::new(&[
            (regs::PROJECT_ID, project),
            (regs::BIOS_PROJECT_ID, 0xC1),
            (regs::MODULE_ID, 0x00),
            (regs::GPU_MODULE_ID, 0x13),
            (regs::EC_VERSION, 79),
            (regs::EC_SUBVERSION, 0),
            (regs::SYSTEM_ID, 0xC8),
            (regs::KB_ID, 0x07),
            (regs::EC_CAPS, caps),
            (regs::ADAPTER_CAPS, adapter),
            (regs::FAN_MODE, 0xA0),
            (regs::AP_EXIST, ap),
            (regs::DEFAULT_MODE, 0x10),
        ]);
        Identity::read(&mut t).unwrap()
    }

    #[test]
    fn reads_the_documented_siblings_values() {
        let i = ident(0x10, 0xFC, 0x02, 0x09);
        assert_eq!(i.project_name(), Some("GK7NXXR"));
        assert!(i.is_gm5tg_family());
        assert!(i.ramfan_1p5());
        assert!(i.lightbar());
        assert!(i.turbo_supported());
        assert!(i.control_app_present());
        assert_eq!(i.ec_version, 79);
    }

    #[test]
    fn doubled_project_numbers_are_recognised() {
        let i = ident(0x20, 0x6C, 0x02, 0x00);
        assert_eq!(i.project_name(), None);
        assert_eq!(i.project_name_if_doubled(), Some("GK7NXXR"));
        assert!(i.is_gm5tg_family());
        assert!(!i.control_app_present());
        assert!(i.ramfan_1p5()); // 0x6C has bit 6
        assert!(i.turbo_supported()); // 0x02 has bit 1
        assert!(!i.lightbar()); // 0x6C has bit 4 clear
    }

    #[test]
    fn unknown_or_other_projects_are_not_claimed() {
        let i = ident(0x1A, 0x00, 0x00, 0x00);
        assert_eq!(i.project_name_if_doubled(), Some("IDY_7Y"));
        assert!(!i.is_gm5tg_family());
        let i = ident(0x77, 0x00, 0x00, 0x00);
        assert_eq!(i.project_name(), None);
        assert!(!i.is_gm5tg_family());
        assert!(!i.ramfan_1p5());
    }

    #[test]
    fn identification_never_writes() {
        let mut t = MockTransport::new(&[]);
        let _ = Identity::read(&mut t);
        assert!(t.writes.is_empty());
    }
}
