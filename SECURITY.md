Security policy
===============

Reporting a problem
-------------------

If you find a bug in the miner that could put computers or mining rewards at
risk, please report it **privately**, not in a public issue:

- on GitHub, open this repository's **Security** tab and choose
  **Report a vulnerability** (private vulnerability reporting);
- without a GitHub account, write to `contact@nember.org`. Please say only
  what the problem is about and leave the details for the reply.

Problems in the node, wallet or network belong to the node repository:
https://github.com/nember-coin/nember/security

Please include what you found, how to reproduce it, and which version you
used. A maintainer will answer as soon as they can. Once a fix is released,
the problem and the fix are described in public, and the reporter is credited
if they wish.

Severity and disclosure
-----------------------

Each problem gets one of these classes (adapted from Bitcoin Core):

- **Critical:** inflation, theft, a consensus split, or remote code execution.
- **High:** a remote crash or denial of service with default settings.
- **Medium:** needs non-default settings, or only degrades service.
- **Low:** hard to exploit, or minor impact.

Details of a problem stay private until a fixed release is out and the
project's own nodes run it. They are then published:

- **Low and Medium:** 14 days after the fixed release.
- **High and Critical:** at least 14 days after the fixed release, and only
  once most of the network runs it.

The release notes say that a release contains security fixes, so everyone
knows to update, even before the details are public.

Nember is a small volunteer project. There is no paid bug bounty at the
moment; if that changes, it will be announced here.

Verifying releases
------------------

Every release file comes with a SHA256 checksum. Compare the checksum of your
download with the published one before running it. If an antivirus flags the
miner, check the checksum first; never turn the antivirus off.

Since nember-miner 1.2.8 the `SHA256SUMS` file is signed (`SHA256SUMS.asc`)
with the Nember release key, fingerprint
`AA67 DC55 D447 A017 DAD4  B7F8 23C2 0160 0D6C 94C0`. How to check:
https://nember.org/docs/security/#check-the-signature
