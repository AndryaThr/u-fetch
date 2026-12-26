---
summary: Réglez l’authentification une fois, sur la collection ou un dossier : les requêtes qu’ils contiennent en héritent. Jetons et mots de passe vont dans le trousseau.
next: variables.md, requests.md, settings.md
---

# Authentification

Choisissez l’authentification sur la collection, un dossier ou une requête. **Hériter du parent**, le choix par défaut d’une requête, prend la plus proche au-dessus d’elle.

| Type                  | `type` dans le fichier | Remarques                                                                                   |
| --------------------- | ---------------------- | ------------------------------------------------------------------------------------------- |
| Clé d’API             | `apikey`               | Dans un en-tête ou dans l’adresse                                                           |
| Jeton Bearer          | `bearer`               | Le préfixe se change                                                                        |
| Basic, Digest         | `basic`, `digest`      |                                                                                             |
| OAuth 2.0             | `oauth2`               | Code d’autorisation avec PKCE, client credentials, mot de passe, code d’appareil, implicite |
| OAuth 1.0a            | `oauth1`               |                                                                                             |
| AWS Signature v4      | `awsv4`                |                                                                                             |
| JWT Bearer, ASAP      | `jwt`, `asap`          | Le jeton est signé à chaque requête                                                         |
| Hawk, Akamai EdgeGrid | `hawk`, `edgegrid`     |                                                                                             |
| NTLM, Negotiate       | `ntlm`, `negotiate`    | Negotiate utilise Kerberos                                                                  |

Une [extension](plugins.md) peut ajouter un autre type.

## Garder les mots de passe hors des fichiers

Écrivez `{{password}}` dans le champ et marquez `password` comme secrète dans l’environnement. Le fichier ne contient alors que le nom.

## OAuth 2.0

L’autorisation s’ouvre dans votre navigateur, et la réponse revient sur un port de cet ordinateur. Le jeton est gardé chiffré, sur cet ordinateur, et renouvelé quand il expire.

## Certificats et proxys

- Une **autorité privée** s’ajoute dans les paramètres, avec les certificats.
- Un **certificat client** (PEM ou PKCS#12) sert pour les hôtes que vous indiquez.
- Le **proxy** est par défaut celui du système. Un autre peut être choisi pour tout, pour une collection ou pour une seule requête.
