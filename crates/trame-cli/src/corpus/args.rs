//! The directories a command is given with `-I`: where an import that
//! starts with `/` is looked for before the directory of the descriptions
//! it reads.
//!
//! The option is that of the commands of `trame-ksy`
//! ([`trame_ksy::args`]), and is given as it is there: once for each
//! directory, before, between or after the other arguments, and it takes
//! one directory, whatever characters its name holds.

use std::ffi::OsStr;
use std::path::PathBuf;

/// The directories given with `-I`, in the order given, then the other
/// arguments; nothing when `-I` is the last of them.
pub fn given<A: AsRef<OsStr>>(args: impl IntoIterator<Item = A>) -> Option<(Vec<PathBuf>, Vec<A>)> {
    let mut args = args.into_iter();
    let (mut dirs, mut others) = (Vec::new(), Vec::new());
    while let Some(arg) = args.next() {
        match arg.as_ref() == "-I" {
            true => dirs.push(PathBuf::from(args.next()?.as_ref())),
            false => others.push(arg),
        }
    }
    Some((dirs, others))
}
