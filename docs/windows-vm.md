# The Windows 11 test machine

Written with the engine core, piece 3.
The recipe below is the plan; it has not been run yet, and the first run fixes whatever it gets wrong.
Nothing is downloaded until the owner gives their click on the card that asks for it.

## Why

The gate's Windows runner runs the Git Bash install at every change.
The virtual machine adds what a runner cannot: WSL Ubuntu, a real desktop, and what plain Windows does with an unsigned file.
A managed work computer is used for no test.

## Where

A Linux computer with KVM and nested virtualisation hosts it, because WSL 2 needs virtualisation inside the machine.
If the owner already has a Windows VM, use that one instead.

## Recipe

1. On the host, check `ls /dev/kvm` and `cat /sys/module/kvm_intel/parameters/nested` (or `kvm_amd`); both must exist and nested must be `Y` or `1`.
2. Install QEMU with libvirt and `virt-install`, and the `swtpm` and OVMF packages that Windows 11 needs (TPM 2.0 and UEFI).
3. After the owner's click, download the Windows 11 evaluation ISO from Microsoft's evaluation centre; accepting Microsoft's terms is the owner's act.
4. Create the machine with 4 virtual CPUs, 8 GiB of memory, a 64 GiB disk, UEFI, a TPM, `host-passthrough` CPU mode so nested virtualisation is exposed, and the VirtIO drivers ISO attached.
5. Install Windows with a local account; skip the network step.
6. Turn on WSL: `wsl --install -d Ubuntu`, then restart.
7. Install Git for Windows, which provides Git Bash and `curl`.
8. Take a snapshot named `clean` before any Roj file is run, so a test starts from a known state.

## What is run there

In Git Bash and in WSL Ubuntu: the one install command, then a new Git Bash window (or `export PATH="$HOME/.local/bin:$PATH"` in WSL's same shell), then `roj --version`, `roj add` for the four named collections in a scratch `ROJ_HOME`, `roj list`, `roj remove` and `roj remove --undo`, and `roj doctor`.
Record what Windows shows for the unsigned file.

## What it cannot show

A company's policy and security tools.
