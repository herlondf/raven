//! Núcleo do Raven: tudo que não depende de tela.

pub mod auth;
pub mod bruno;
pub mod codegen;
pub mod cookies;
pub mod curl;
pub mod data;
pub mod diff;
pub mod docs;
mod error;
pub mod file;
pub mod git;
pub mod graphql;
pub mod history;
pub mod home;
pub mod http;
pub mod import;
pub mod mock;
mod model;
pub mod monitor;
pub mod openapi;
pub mod postman;
pub mod report;
pub mod script;
mod servers;
pub mod session;
pub mod sign;
pub mod stream;
pub mod suggest;
mod vars;
pub mod webhook;
pub mod workspace;

#[cfg(test)]
mod testutil;

pub use error::Error;
pub use model::{
    ApiKeyIn, Auth, Body, Example, ExampleWhen, GraphQl, OAuthGrant, Part, Request, RequestOptions,
    Scripts,
};
pub use session::{
    Event, RunItem, RunOptions, RunReport, SendOutcome, Session, VarInfo, WorkspaceInfo,
};
pub use vars::{DYNAMIC as DYNAMIC_VARS, resolve_vars};
pub use workspace::{
    ClientCert, EnvVar, Environment, FolderConfig, Node, Workspace, WorkspaceConfig,
};
