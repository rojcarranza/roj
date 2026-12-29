# Runs a command while no other case that calls this one runs its own: perl proofs/cases/alone.pl <command>...
# For a proof check that runs rules side by side. Each "cargo test -p roj" replaces target/debug/roj, on a Mac even
# when nothing changed, while the tests of another case start it. The system drops the lock when this process ends, however it
# ends, and the command does not inherit it, so a program the command leaves behind cannot keep it.
use strict;
use warnings;
use Fcntl qw(:flock);

my $target = $ENV{CARGO_TARGET_DIR} || "target";
mkdir $target;
open my $lock, ">>", "$target/cases.lock" or die "cannot open $target/cases.lock: $!\n";
flock $lock, LOCK_EX or die "cannot lock $target/cases.lock: $!\n";
$ENV{ROJ_CASES_ALONE} = "yes";
exit(system(@ARGV) == 0 ? 0 : 1);
