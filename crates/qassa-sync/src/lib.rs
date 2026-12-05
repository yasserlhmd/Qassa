//! Qassa's built-in sync: devices that belong to one person pair with a
//! nine-digit code and then keep the brand kit, settings and projects
//! (with their media) the same on every device, peer to peer.
//!
//! Connections run over [iroh](https://iroh.computer): QUIC between device
//! keys, direct on the local network or through NAT hole punching, and
//! through iroh's public relays only when nothing direct works. Everything
//! is end-to-end encrypted; no server of Qassa's is involved.

pub mod item;
pub mod node;
pub mod pair;
pub mod session;
pub mod stamp;
pub mod store;

pub use item::{Item, Value};
pub use node::{Config, DeviceStatus, Event, Network, Node, Status};
pub use store::{Applied, Collection, Policy, Store};
