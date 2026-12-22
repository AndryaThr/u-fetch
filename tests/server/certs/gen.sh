#!/bin/sh
# Régénère les certificats de TEST (clés factices, commitées volontairement).
# Usage : sh gen.sh  (OpenSSL ≥ 3). Valides 10 ans.
set -e
cd "$(dirname "$0")"
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=u-fetch test CA" \
  -keyout ca.key -out ca.crt \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign"
openssl req -newkey rsa:2048 -nodes -subj "/CN=localhost" -keyout server.key -out server.csr
printf "subjectAltName=DNS:localhost,IP:127.0.0.1\nbasicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n" > server.ext
openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 3650 \
  -extfile server.ext -out server.crt
rm -f server.csr server.ext ca.srl

# Certificat client signé par la CA de test, exporté aussi en PKCS#12 (mot de passe clientpass).
openssl req -newkey rsa:2048 -nodes -subj "/CN=ufetch-client" -keyout client.key -out client.csr
printf "basicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=clientAuth\n" > client.ext
openssl x509 -req -in client.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 3650 \
  -extfile client.ext -out client.crt
openssl pkcs12 -export -out client.p12 -inkey client.key -in client.crt -certfile ca.crt \
  -passout pass:clientpass -certpbe PBE-SHA1-3DES -keypbe PBE-SHA1-3DES -macalg sha1
# Mêmes identités sous les autres formes de clé : PKCS#1, chiffrée (clientpass), courbe elliptique (SEC1).
openssl rsa -in client.key -traditional -out client-pkcs1.key
openssl pkcs8 -topk8 -v2 aes-256-cbc -in client.key -passout pass:clientpass -out client-encrypted.key
openssl ecparam -name prime256v1 -genkey -noout -out client-ec.key
openssl req -new -key client-ec.key -subj "/CN=ufetch-client-ec" -out client.csr
openssl x509 -req -in client.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 3650 \
  -extfile client.ext -out client-ec.crt
rm -f client.csr client.ext ca.srl

# Certificats volontairement invalides : expiré (signé par la CA) et auto-signé.
printf "subjectAltName=DNS:localhost,IP:127.0.0.1\nbasicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n" > expired.ext
openssl req -newkey rsa:2048 -nodes -subj "/CN=localhost" -keyout expired.key -out expired.csr
openssl x509 -req -in expired.csr -CA ca.crt -CAkey ca.key -CAcreateserial \
  -not_before 20200101000000Z -not_after 20210101000000Z -extfile expired.ext -out expired.crt
openssl req -x509 -newkey rsa:2048 -nodes -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" -days 3650 -keyout selfsigned.key -out selfsigned.crt
rm -f expired.csr expired.ext ca.srl
