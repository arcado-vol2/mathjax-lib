pub mod font;
mod fonts;
pub mod mathml;
mod opdict;

use crate::{MathStyle, node::Node};

/// Rendered formula; sizes are in em of the font size the formula is shown at.
#[derive(Debug)]
pub struct Rendered<T> {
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

/// Box of a laid out node in em of the formula's font size.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BoxSize {
    pub width: f32,
    pub height: f32,
    pub depth: f32,
    pub italic: f32,
}

/// Layout state inherited by children: TeX style, font size relative to the formula and cramped style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ctx {
    pub style: MathStyle,
    pub size: f32,
    pub cramped: bool,
}

pub trait Render {
    type Output;

    fn render(&self, nodes: &[Node]) -> Result<Rendered<Self::Output>, RenderError>;

    fn write(&self, node: &Node, out: &mut Self::Output, ctx: Ctx) -> Result<BoxSize, RenderError>;
}
