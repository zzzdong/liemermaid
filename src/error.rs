use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParseError {
    #[error("winnow parse error: {0}")]
    Winnow(String),

    #[error("no diagram found in input")]
    NoDiagram,

    #[error("unsupported diagram type")]
    UnsupportedDiagram,
}

#[derive(Error, Debug)]
pub enum DiagramError {
    #[error("parse error: {0}")]
    Parse(#[from] ParseError),

    /// 语法已解析、但数据本身不合法（如 pie 的数值为负 / 总和为 0）。
    #[error("invalid diagram data: {0}")]
    InvalidData(String),

    #[error("render error: {0}")]
    RenderError(String),
}

pub type ParseResult<T> = std::result::Result<T, ParseError>;
pub type DiagramResult<T> = std::result::Result<T, DiagramError>;
