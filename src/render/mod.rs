pub mod mathml;
use crate::{MathStyle, node::Node};

#[derive(Debug)]
pub struct Rendered<T> {
    pub data: T,
    height: f32,
    width: f32
}

#[derive(Debug)]
pub enum RenderError {
    FmtError(std::fmt::Error)
}

impl From<std::fmt::Error> for RenderError {
    fn from(value: std::fmt::Error) -> Self {
        Self::FmtError(value)
    }
}


pub(crate) trait Render {
    type Output;

    fn render(&self, nodes: &[Node]) -> Result<Rendered<Self::Output>, RenderError>;

    fn write(&self, node: &Node, out: &mut Self::Output, style: MathStyle) -> Result<(), RenderError>;
}

pub enum StyleContext {
    Display,
    Text,
    Script,
    SciptsScript
}