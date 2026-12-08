//! Núcleo do Raven: tudo que não depende de tela.

pub mod auth;
pub mod codegen;
pub mod cookies;
pub mod curl;
mod error;
pub mod file;
pub mod history;
pub mod http;
pub mod mock;
mod model;
pub mod monitor;
pub mod postman;
pub mod script;
mod servers;
pub mod session;
mod vars;
pub mod webhook;
pub mod workspace;

#[cfg(test)]
mod testutil;

pub use error::Error;
pub use model::{
    ApiKeyIn, Auth, Body, Example, OAuthGrant, Part, Request, RequestOptions, Scripts,
};
pub use session::{Event, RunReport, SendOutcome, Session, VarInfo, WorkspaceInfo};
pub use vars::{DYNAMIC as DYNAMIC_VARS, resolve_vars};
pub use workspace::{EnvVar, Environment, FolderConfig, Node, Workspace, WorkspaceConfig};
