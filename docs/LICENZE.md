# Licenze Alpha Audio

## File di licenza

Uno per plug-in, in:

- macOS: `~/Library/Application Support/Alpha Audio/Licenses/<id>.alphalicense`
- Windows: `%APPDATA%\Alpha Audio\Licenses\<id>.alphalicense`

```json
{
  "product": "alpha-d-nox",
  "productName": "Alpha D-NOX",
  "holder": "Mario Rossi",
  "email": "mario@example.com",
  "type": "free",
  "issued": 1764345600,
  "key": "ALPHA-7F3A-19C2-B04E-D581",
  "token": "<payload>.<firma>"
}
```

Conta solo `token`; gli altri campi servono per mostrarla all'utente.

## Token

`base64url(payload JSON) + "." + base64url(firma Ed25519 di 64 byte)` (base64url senza `=`).

La firma è calcolata sui **byte del payload così come sono codificati**. Il payload contiene
`product`, `holder`, `email`, `type` (`free` oggi; `full`, `trial`… in futuro), `issued` e `serial`.

Chiave pubblica (base64): vedi `keys/license-public.key`.

## Verifica nei plug-in JUCE (quando servirà)

JUCE non include Ed25519, quindi conviene aggiungere [Monocypher](https://monocypher.org)
(due file C, licenza BSD/CC0) e il suo modulo `monocypher-ed25519`:

1. leggi il file `<id>.alphalicense` e prendi `token`;
2. dividi sul `.`, decodifica le due parti da base64url;
3. `crypto_ed25519_check(firma, chiavePubblica, payload, lunghezza) == 0` → firma valida;
4. controlla che `product` sia l'id del plug-in.

Finché le licenze sono gratuite i plug-in non devono bloccare nulla: conviene introdurre il
controllo solo insieme alle licenze a pagamento.

## Licenze a pagamento (in futuro)

Oggi la chiave privata è dentro l'app (secret `ALPHA_LICENSE_SIGNING_KEY`, iniettato da GitHub Actions),
quindi chiunque abbia l'app può creare una licenza: va bene per licenze gratuite.
Per vendere i plug-in la firma si sposta su un server (per esempio un webhook di Lemon Squeezy, Gumroad o Paddle
su Cloudflare Workers). Il negozio, dopo il pagamento, genera lo stesso token con la stessa chiave
e l'app lo attiva incollando il codice. I plug-in non cambiano.
