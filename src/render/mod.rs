#[cfg(any(feature = "mathml", feature = "omml"))]
mod common;
#[cfg(any(feature = "mathml", feature = "custom"))]
pub(crate) mod font;
#[cfg(any(feature = "mathml", feature = "custom"))]
mod fonts;
#[cfg(feature = "mathml")]
pub(crate) mod mathml;
#[cfg(feature = "omml")]
pub(crate) mod omml;
#[cfg(any(feature = "mathml", feature = "omml"))]
#[cfg_attr(not(feature = "mathml"), allow(dead_code))]
mod opdict;

use crate::Formula;

/// Size of a formula in em of the font size it is shown at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    /// Height above the baseline.
    pub height: f32,
    /// Depth below the baseline.
    pub depth: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rendered<T> where  T: Clone {
    pub data: T,
    /// `None` if the layout is left to the application that shows the formula.
    pub size: Option<Size>,
    /// Characters the font has no glyph for: the browser draws them with another font, so sizes may be off.
    pub missing: Vec<char>,
}

#[derive(Debug)]
pub enum RenderError {
    FmtError(std::fmt::Error),
    /// A construct the output format cannot express.
    Unsupported(String),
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
