//! One set of scripted scenarios, runnable headless, in the desktop simulator and on a
//! real television.

pub mod demo;
pub mod headless;
pub mod link;
pub mod picture;
pub mod scenario;

pub use headless::{Catalogue, Headless};
pub use picture::Picture;
pub use scenario::{Driver, Scenario};
