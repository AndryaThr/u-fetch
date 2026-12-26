---
summary: Set the authentication once, on the collection or a folder: the requests inside inherit it. Tokens and passwords go to the keychain.
next: variables.md, requests.md, settings.md
---

# Authentication

Choose the authentication on the collection, a folder or a request. **Inherit from parent**, the default choice of a request, uses the closest one above it.

| Type                  | `type` in the file  | Notes                                                                             |
| --------------------- | ------------------- | --------------------------------------------------------------------------------- |
| API key               | `apikey`            | In a header or in the query                                                       |
| Bearer token          | `bearer`            | The prefix can be changed                                                         |
| Basic, Digest         | `basic`, `digest`   |                                                                                   |
| OAuth 2.0             | `oauth2`            | Authorization code with PKCE, client credentials, password, device code, implicit |
| OAuth 1.0a            | `oauth1`            |                                                                                   |
| AWS Signature v4      | `awsv4`             |                                                                                   |
| JWT Bearer, ASAP      | `jwt`, `asap`       | The token is signed for each request                                              |
| Hawk, Akamai EdgeGrid | `hawk`, `edgegrid`  |                                                                                   |
| NTLM, Negotiate       | `ntlm`, `negotiate` | Negotiate uses Kerberos                                                           |

A [plugin](plugins.md) can add another type.

## Keep passwords out of files

Write `{{password}}` in the field and mark `password` as secret in the environment. The file then contains only the name.

## OAuth 2.0

The authorization opens in your browser, and the answer comes back to a port of this computer. The token is kept encrypted, on this computer, and refreshed when it expires.

## Certificates and proxies

- A **private authority** is added in Settings, under certificates.
- A **client certificate** (PEM or PKCS#12) is used for the hosts you give.
- The **proxy** is the one of the system by default. Another one can be set for everything, for a collection or for one request.
