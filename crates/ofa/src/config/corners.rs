/// Shared logical-pixel radii for native-style chrome, independent of the
/// terminal grid. Small badges/keycaps retain a tighter curve than controls.
/// Generous on purpose: soft corners read as calm, and every surface shares
/// these three so nothing looks sharper than its neighbour.
pub(crate) const PANEL: f32 = 16.;
pub(crate) const CONTROL: f32 = 12.;
pub(crate) const SMALL: f32 = 8.;
