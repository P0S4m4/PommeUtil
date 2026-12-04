//! Typed object identities, domain collections, and path resolution.

mod arena;
mod id;
mod model;
mod path;
mod resolve;
mod view;

pub use id::{AccountId, ConfigNodeId, ServerId};
pub use model::{
    Account, ConfigNode, ConfigNodeKind, ConfigTree, ConfigTreeError, ObjectModel,
    ObjectModelError, Server,
};
pub use path::{ObjectPath, PathSegment, RootObject};
pub use resolve::{ObjectResolver, ResolveError, ResolvedObject};
pub use view::{ObjectKind, ObjectView};
