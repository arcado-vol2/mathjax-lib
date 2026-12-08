pub(crate) mod ams;
pub(crate) mod base;

use crate::node::Node;
use crate::parser::{Delimiter, EnvHandler, Handler};

/// TeX packages of MathJax, named as in its `Configuration.create` calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Package {
    Action,
    Ams,
    Amscd,
    Autoload,
    Base,
    Bbm,
    Bboldx,
    Bbox,
    Begingroup,
    Boldsymbol,
    Braket,
    Bussproofs,
    Cancel,
    Cases,
    Centernot,
    Color,
    Colortbl,
    Colorv2,
    Configmacros,
    Dsfont,
    Empheq,
    Enclose,
    Extpfeil,
    Fontsizev3,
    Gensymb,
    Html,
    Mathtools,
    Mhchem,
    Newcommand,
    Noerrors,
    Noundefined,
    Physics,
    Require,
    Setoptions,
    Tagformat,
    Texhtml,
    Textcomp,
    Textmacros,
    Unicode,
    Units,
    Upgreek,
    Verb,
}

/// Lookup tables of one package.
pub(crate) struct Tables {
    pub symbols: &'static phf::Map<&'static str, Node>,
    pub delimiters: &'static phf::Map<&'static str, Delimiter>,
    pub not_remap: &'static phf::Map<&'static str, &'static str>,
    pub special: &'static phf::Map<char, Handler>,
    pub macros: &'static phf::Map<&'static str, Handler>,
    pub environments: &'static phf::Map<&'static str, EnvHandler>,
}

impl Package {
    pub(crate) fn tables(self) -> &'static Tables {
        match self {
            Self::Base => &base::TABLES,
            Self::Ams => &ams::TABLES,
            other => todo!("package {other:?}"),
        }
    }
}
