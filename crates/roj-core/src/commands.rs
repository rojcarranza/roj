//! One module per command, named like the command; each holds that command's rule.

mod add;
mod doctor;
mod list;
mod load;
mod outdated;
mod remove;
mod update;

pub use add::{AddArgs, add};
pub use doctor::{DoctorArgs, doctor};
pub use list::{ListArgs, list};
pub use load::{LoadArgs, load};
pub use outdated::{OutdatedArgs, outdated};
pub use remove::{RemoveArgs, remove};
pub use update::{UpdateArgs, update};
