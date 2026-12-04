use std::fmt::{Write, format};

use crate::LineBreak::No;
use crate::node::{NodeKind, FontStyle, Length};
use crate::token::Code::Math;
use crate::{P_HEIGHT, render::*};

pub struct MathML {
    display: bool
}

impl MathML {
    pub fn new() -> Self {
        Self {display: true}
    }
}

fn font_to_ml(font: &FontStyle) -> &str {
    match font {
        FontStyle::Normal => "",
        FontStyle::Bold => " mathvariant=\"bold\"",
        FontStyle::Italic | FontStyle::MathItalic => " mathvariant=\"italic\"",
        FontStyle::BoldItalic => " mathvariant=\"bold-italic\"",
        FontStyle::DoubleStruck => " mathvariant=\"double-struck\"",
        FontStyle::Fraktur => " mathvariant=\"fraktur\"",
        FontStyle::BoldFraktur => " mathvariant=\"bold-fraktur\"",
        FontStyle::Script => " mathvariant=\"script\"",
        FontStyle::BoldScript => " mathvariant=\"bold-script\"",
        FontStyle::SansSerif => " mathvariant=\"sans-serif\"",
        FontStyle::BoldSansSerif => " mathvariant=\"bold-sans-serif\"",
        FontStyle::SansSerifItalic => " mathvariant=\"sans-serif-italic\"",
        FontStyle::SansSerifBoldItalic => " mathvariant=\"sans-serif-bold-italic\"",
        FontStyle::Monospace => " mathvariant=\"monospace\"",
        FontStyle::Calligraphic => " mathvariant=\"script\"",
        FontStyle::BoldCalligraphic => " mathvariant=\"bold-script\"",
        FontStyle::OldStyle => " mathvariant=\"normal\"",
    }
}

fn stretchy_to_ml(stretchy: &bool) -> &str {
    if *stretchy {" stretchy=\"true\""} else {""}
}

fn large_to_ml(large: &bool) -> &str {
    if *large {" largeop=\"true\""} else {""}
}

fn movable_limits_to_ml(movable_limits: &bool) -> &str {
    if *movable_limits {" movablelimits=\"true\""} else {""}
}

fn length_to_ml(length: &Length) -> String {
    format!("{0}{1}", length.value, length.unit.to_str())
}

fn frac_size_attr_from_style(style: &MathStyle) -> String {
    let h = match style {
        MathStyle::Display => {
            1.45 * P_HEIGHT
            
        },
        MathStyle::Script | MathStyle::ScriptScript | MathStyle::Text => {
            0.85 * P_HEIGHT
        }
    };
    format!("\"{h}em\"")
}

impl Render for MathML {
    type Output = String;

    fn render(&self, nodes: &[Node]) -> Result<Rendered<Self::Output>, RenderError> {
        let mut out = String::from("<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\">");
        let style = if self.display {
            MathStyle::Display
        } else {
            MathStyle::Text
        };
        for node in nodes {
            Self::write(&self, node, &mut out, style)?;
        }
        out.push_str("</math>");
        Ok(Rendered { data: out, height: 0f32, width: 0f32 })
    }

    fn write(&self, node: &Node, out: &mut Self::Output, style: MathStyle) -> Result<(), RenderError> {
        match &node.kind {
            NodeKind::Row(row) => {
                write!(out, "<mrow>")?;
                for n in row {
                    self.write(n, out, style)?
                }
                write!(out, "</mrow>")?;
            },
            NodeKind::Identifier { content, font } => {
                let ft_arg = font_to_ml(font);
                write!(out, "<mi{ft_arg}>{content}</mi>")?;
            },
            NodeKind::Number { content, font } => {
                let ft_arg = font_to_ml(font);
                write!(out, "<mn{ft_arg}>{content}</mn>")?;
            },
            NodeKind::Text { content, font } => {
                match font {
                    FontStyle::Normal => {
                        write!(out, "<mtext>{content}</mtext>")?;
                    },
                    FontStyle::Bold => {
                        write!(out, "<mtext mathvariant=\"bold\">{content}</mtext>")?;
                    },
                    FontStyle::Italic => {
                        write!(out, "<mtext mathvariant=\"italic\">{content}</mtext>")?;
                    },
                    FontStyle::BoldItalic => {
                        write!(out, "<mi mathvariant=\"bold-italic\">{content}</mi>")?;
                    },
                    FontStyle::DoubleStruck => {
                        write!(out, "<mi mathvariant=\"double-struck\">{content}</mi>")?;
                    },
                    FontStyle::Fraktur => {
                        write!(out, "<mi mathvariant=\"fraktur\">{content}</mi>")?;
                    },
                    FontStyle::BoldFraktur => {
                        write!(out, "<mi mathvariant=\"bold-fraktur\">{content}</mi>")?;
                    },
                    FontStyle::Script => {
                        write!(out, "<mi mathvariant=\"script\">{content}</mi>")?;
                    },
                    FontStyle::BoldScript => {
                        write!(out, "<mi mathvariant=\"bold-script\">{content}</mi>")?;
                    },
                    FontStyle::SansSerif => {
                        write!(out, "<mi mathvariant=\"sans-serif\">{content}</mi>")?;
                    },
                    FontStyle::BoldSansSerif => {
                        write!(out, "<mi mathvariant=\"bold-sans-serif\">{content}</mi>")?;
                    },
                    FontStyle::SansSerifItalic => {
                        write!(out, "<mi mathvariant=\"sans-serif\">{content}</mi>")?;
                    },
                    FontStyle::SansSerifBoldItalic => {
                        write!(out, "<mi mathvariant=\"bold-sans-serif\">{content}</mi>")?;
                    },
                    FontStyle::Monospace => {
                        write!(out, "<mi mathvariant=\"monospace\">{content}</mi>")?;
                    },
                    FontStyle::Calligraphic => {
                        write!(out, "<mi mathvariant=\"script\">{content}</mi>")?;
                    },
                    FontStyle::BoldCalligraphic => {
                        write!(out, "<mi mathvariant=\"bold-script\">{content}</mi>")?;
                    },
                    FontStyle::OldStyle => {
                        write!(out, "<mn mathvariant=\"normal\">{content}</mn>")?;
                    },
                    FontStyle::MathItalic => {
                        out.write_str("<mrow>")?;
                        let mut first = true;
                        for ch in content.chars() {
                            if !first {
                                out.push_str("<mo>&#x2062;</mo>");
                            }
                            first = false;
                            write!(out, "<mi>{}</mi>", ch)?;
                        }
                        out.write_str("</mrow>")?;
                    }
                }
            }
            NodeKind::Operator { 
                content, 
                font, 
                stretchy, 
                large, 
                limits: _, 
                movable_limits 
            } => {
                let ft_arg = font_to_ml(font);
                let sy_arg = stretchy_to_ml(stretchy);
                let le_arg = large_to_ml(large);
                let ms_arg = movable_limits_to_ml(movable_limits);
                
                write!(out, "<mo{ft_arg}{sy_arg}{le_arg}{ms_arg}>{content}</mo>")?;
            },
            NodeKind::Op { body, limits, movable_limits } => {
                out.write_str("<mrow>")?;
                for n in body {
                    Self::write(&self, n, out, style)?;
                }
                out.write_str("</mrow>")?;
            }
            NodeKind::Space { width, no_break } => {
                let line_break = if *no_break {" linebreak=\"nobreak\""} else {""};
                write!(out, "<mpspace width=\"{}\"{line_break}></mpspace>", length_to_ml(width))?;
            },
            NodeKind::Frac { 
                numerator,
                denominator, 
                thickness, 
                open, 
                close 
            } => {
                    let h = frac_size_attr_from_style(&style);
                    if let Some(open) = open {
                        write!(out, "<mo minsize={h} maxsize={h}>{open}</mo>")?;
                    }
                    if let Some(thickness) = thickness {
                        write!(out, "<mfrac linethickness=\"{}\">", length_to_ml(thickness))?;
                    } else {
                        out.write_str("<mfrac>")?;
                    }
                    Self::write(&self, numerator, out, style)?;
                    Self::write(&self, denominator, out, style)?;
                    out.write_str("</mfrac>")?;
                    if let Some(close) = close {
                        write!(out, "<mo minsize={h} maxsize={h}>{close}</mo>")?;
                    }
                    
            },
            NodeKind::Root { 
                radicand, 
                index, 
                up, 
                left 
            } => {
                out.write_str("<mroot>")?;
                Self::write(&self, radicand, out, style)?;
                if let Some(index) = index {
                    match (up, left) {
                        (None, None) => Self::write(&self, index, out, style)?,
                        (Some(up), None) => {
                            let up = length_to_ml(up);
                            write!(out, "<mpadded voffset=\"{up}\">")?;
                            Self::write(&self, index, out, style)?;
                            out.write_str("</mpadded>")?;
                        },
                        (None, Some(left)) => {
                            let left = length_to_ml(left);
                            write!(out, "<mpadded width=\"{left}\">")?;
                            Self::write(&self, index, out, style)?;
                            out.write_str("</mpadded>")?;
                        },
                        (Some(up), Some(left)) => {
                            let up = length_to_ml(up);
                            let left = length_to_ml(left);
                            write!(out, "<mpadded width=\"{left}\" voffset=\"{up}\">")?;
                            Self::write(&self, index, out, style)?;
                            out.write_str("</mpadded>")?;
                        }
                    }
                    
                }
                println!("root: {left:?}   {up:?}");
                out.write_str("</mroot>")?;
            },
            NodeKind::Script { base, sub, sup } => {
                match (sub, sup) {
                    (None, None) => unreachable!("Script can't be both without sub and sup"),
                    (Some(sub), None) => {
                        out.write_str("<msub>")?;
                        Self::write(&self, base, out, style)?;
                        Self::write(&self, sub, out, style)?;
                        out.write_str("</msub>")?;
                    },
                    (None, Some(sup)) => {
                        out.write_str("<msup>")?;
                        Self::write(&self, base, out, style)?;
                        Self::write(&self, sup, out, style)?;
                        out.write_str("</msup>")?;
                    },
                    (Some(sub), Some(sup)) => {
                        out.write_str("<msubsup>")?;
                        Self::write(&self, base, out, style)?;
                        Self::write(&self, sub, out, style)?;
                        Self::write(&self, sup, out, style)?;
                        out.write_str("</msubsup>")?;
                    }
                }
            },
            NodeKind::UnderOver { 
                base, 
                under, 
                over, 
                scripts
            } => {
                if *scripts && matches!(**base, Node { kind: NodeKind::Op {movable_limits: true, ..}, .. }) && style != MathStyle::Display {
                    match (under, over) {
                        (None, None) => unreachable!("UnderOver can't be both without under and over"),
                        (Some(under), None) => {
                            out.write_str("<msub>")?;
                            Self::write(&self, base, out, style)?;
                            Self::write(&self, under, out, style)?;
                            out.write_str("</msub>")?;
                        },
                        (None, Some(over)) => {
                            out.write_str("<msup>")?;
                            Self::write(&self, base, out, style)?;
                            Self::write(&self, over, out, style)?;
                            out.write_str("</msup>")?;
                        },
                        (Some(under), Some(over)) => {
                            out.write_str("<msubsup>")?;
                            Self::write(&self, base, out, style)?;
                            Self::write(&self, under, out, style)?;
                            Self::write(&self, over, out, style)?;
                            out.write_str("</msubsup>")?;
                        }
                    }
                } else {
                    match (under, over) {
                        (None, None) => unreachable!("UnderOver can't be both without under and over"),
                        (Some(under), None) => {
                            out.write_str("<munder>")?;
                            Self::write(&self, base, out, style)?;
                            Self::write(&self, under, out, style)?;
                            out.write_str("</munder>")?;
                        },
                        (None, Some(over)) => {
                            out.write_str("<mover>")?;
                            Self::write(&self, base, out, style)?;
                            Self::write(&self, over, out, style)?;
                            out.write_str("</mover>")?;
                        },
                        (Some(under), Some(over)) => {
                            out.write_str("<munderover>")?;
                            Self::write(&self, base, out, style)?;
                            Self::write(&self, under, out, style)?;
                            Self::write(&self, over, out, style)?;
                            out.write_str("</munderover>")?;
                        }
                    }
                }
            },
            NodeKind::Accent { base, accent, stretchy } => {
                out.write_str("<mover>")?;
                Self::write(&self, base, out, style)?;
                let s_arg = stretchy_to_ml(stretchy);
                write!(out, "<mo{s_arg}>{accent}</mo></mover>")?;
            },
            NodeKind::Fenced { open, close, body } => {
                out.write_str("<mrow>")?;
                if let Some(open) = open {
                    write!(out, "<mo>{}</mo>", open)?;
                }
                for node in body {
                    Self::write(&self, node, out, style)?
                }
                if let Some(close) = close {
                    write!(out, "<mo>{}</mo>", close)?;
                }
            },
            NodeKind::BigDelimiter { content, size } => {
                if let Some(content) = content {
                    write!(out, "<mo minsize=\"{size}em\" maxsize=\"{size}em\">{content}</mo>")?;
                } else {
                    write!(out, "<mo minsize=\"{size}em\" maxsize=\"{size}em\"></mo>")?;
                }
            },
            NodeKind::Not(contnet) => {
                out.write_str("<mpadded width=\"0\"><mtext>&#x29F8;</mtext></mpadded>")?;
                Self::write(&self, contnet, out, style)?;
            },
            NodeKind::Style { style: n_style, body } => {
                let args = match style {
                    MathStyle::Display => "displaystyle=\"true\" scriptlevel=\"0\"",
                    MathStyle::Text => "displaystyle=\"false\" scriptlevel=\"0\"",
                    MathStyle::Script => "displaystyle=\"false\" scriptlevel=\"1\"",
                    MathStyle::ScriptScript => "displaystyle=\"false\" scriptlevel=\"2\"",
                };
                write!(out, "<mstyle {args}>")?;
                for n in body {
                    Self::write(&self, n, out, *n_style)?;
                }
                out.write_str("</mstyle>")?;
            },
            NodeKind::Size { scale, body } => {
                write!(out, "<mstyle mathsize=\"{scale}em\">")?;
                for n in body {
                    Self::write(&self, n, out, style)?;
                }
                out.write_str("</mstyle>")?;
            },
            NodeKind::Choice(body) => {
                match style {
                    MathStyle::Display => {
                        Self::write(&self, &body[0], out, style)?;
                    },
                    MathStyle::Text => {
                        Self::write(&self, &body[1], out, style)?;
                    },
                    MathStyle::Script => {
                        Self::write(&self, &body[2], out, style)?;
                    },
                    MathStyle::ScriptScript => {
                        Self::write(&self, &body[3], out, style)?;
                    }
                }
            },
            NodeKind::Phantom { body, keep_width, keep_height } => {
                println!("{keep_width}, {keep_width}");
                match (keep_width, keep_height) {
                    (true, true) => {
                        out.write_str("<mphantom>")?;
                        Self::write(&self, body, out, style)?;
                        out.write_str("</mphantom>")?;
                    },
                    (true, false) => {
                        out.write_str("<mpadded width=\"0\"><mphantom>")?;
                        Self::write(&self, body, out, style)?;
                        out.write_str("</mphantom></mpadded>")?;
                    },
                    (false, true) => {
                        out.write_str("<mpadded height=\"0\" depth=\"0\"><mphantom>")?;
                        Self::write(&self, body, out, style)?;
                        out.write_str("</mphantom></mpadded>")?;
                    },
                    (false, false) => unreachable!("Phantom command can't produce both keep_height false and keep_width false")
                }
            },
            NodeKind::Smash { body, height, depth } => {
                let args = match (height, depth) {
                    (true, true) | (false, false) => " height=\"0\" depth=\"0\"",
                    (true, false) => "height=\"0\"",
                    (false, true) => "depth=\"0\"",
                };
                write!(out, "<mpadded{args}>")?;
                Self::write(&self, body, out, style)?;
                out.write_str("</mpadded>")?;
            },
            NodeKind::Lap { body, left } => {
                let l_arg = if *left {" lspace=\"-1width\""} else {""};
                write!(out, "<mpadded width=\"0\"{l_arg}>")?;
                Self::write(&self, body, out, style)?;
                out.write_str("</mpadded>")?;
            },
            NodeKind::Shift { body, dx, dy } => {
                if let Some(dx) = dx {
                    let a_dx = length_to_ml(dx);
                    let ndx = Length {value: dx.value * -1f32, ..*dx};
                    let a_ndx = length_to_ml(&ndx);
                    write!(out, "<mrow style=\"margin-left:{a_dx}; margin-right:{a_ndx}\">")?;
                }
                if let Some(dy) = dy {
                    write!(out, "<mpadded voffset=\"{}\">", length_to_ml(dy))?;
                }
                Self::write(&self, body, out, style)?;
                if dy.is_some() {
                    out.write_str("</mpadded>")?;
                }
                if dx.is_some() {
                    out.write_str("</mrow>")?;
                }
            },
            NodeKind::Rule { 
                width, height, 
                depth, raise,
                blank 
            } => {
                let bg_arg = if *blank {""} else {" mathbackground=\"black\""};
                let d_arg = if depth.value == 0f32 {String::new()} else {
                    format!(" depth=\"{}\"", length_to_ml(depth))
                };
                if let Some(raise) = raise {
                    write!(out, "<mpadded voffset=\"{0}\" height=\"+{0}\">", length_to_ml(raise))?;
                }
                write!(out, "<mspace width=\"{0}\" height=\"{1}\"{d_arg}{bg_arg}></mspace>", length_to_ml(width), length_to_ml(height))?;
                if raise.is_some() {
                    out.write_str("</mpadded>")?;
                }
            },
            NodeKind::Boxed { body, width, align, frame } => {
                //todo!
                out.write_str("<menclose notation=\"box\">")?;
                for n in body {
                    Self::write(&self, n, out, style)?;
                }
                out.write_str("</menclose>")?;
            }
            _ => unimplemented!("Wait for it")
        }
        Ok(())
    }
}