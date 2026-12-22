The software that runs [Let's Encrypt](https://letsencrypt.org): it checks
that you control a domain, then issues a certificate for it. Certificate
issuance is automated.

Each part does one job and trusts the others as little as it can. The parts
that need the internet are kept away from the one that signs. See
[[view:zones]].

### Where this comes from

This is an unofficial model, written for rustc4 from the public
[Boulder source](https://github.com/letsencrypt/boulder/tree/99f7d7c34c5c78db72b027f7f10468d0cfa9a0df)
as it was on 18 December 2026. Let's Encrypt did not write or review it.

It shows what the configuration in `test/config` connects. The production
setup is not public, so [[view:perspectives]] shows the test setup.

### Where the README differs

Boulder's README draws the certificate authority calling the publisher. In
the code and the configuration it asks the registration authority, which
calls the publisher.

### Left out

- Merkle tree certificates, which are still being built
- the email exporter, Zendesk requests and the CRL storer's own lookups,
  which `test/config` does not connect
- monitoring, logging, service discovery and the database proxy
