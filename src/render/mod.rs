#[cfg(any(feature = "mathml", feature = "custom"))]
pub(crate) mod font;
#[cfg(any(feature = "mathml", feature = "custom"))]
mod fonts;
#[cfg(feature = "mathml")]
pub(crate) mod mathml;
#[cfg(feature = "mathml")]
mod opdict;

use crate::Formula;

/// Rendered formula; sizes are in em of the font size the formula is shown at.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered<T> where  T: Clone {
    pub data: T,
    pub width: f32,
    /// Height above the baseline.
    pub height: f32,
    /// Depth below the baseline.
    pub depth: f32,
    /// Characters the font has no glyph for: the browser draws them with another font, so sizes may be off.
    pub missing: Vec<char>,
}

#[derive(Debug)]
pub enum RenderError {
    FmtError(std::fmt::Error),
}

impl From<std::fmt::Error> for RenderError {
    fn from(value: std::fmt::Error) -> Self {
        Self::FmtError(value)
    }
}

pub trait Render {
    type Output: Clone + PartialEq;

    fn render(&self, formula: &Formula) -> Result<Rendered<Self::Output>, RenderError>;
}
