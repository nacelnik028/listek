# Spojení mobilu s počítačem

Počítač čeká (`src/link.rs`), mobil volá a rozhoduje, co kam patří (`core/Sync.kt`).

**QR kód** `LISTEK1:<adresy oddělené +>:<port>:<otisk certifikátu>:<heslo>`, šestnáctkově velkými písmeny.

**Spojení** je TLS. Mobil věří jedinému certifikátu, a to tomu s otiskem SHA-256 z QR kódu. První zpráva je
`hello` s heslem. Bez ní počítač spojení zavře.

**Zpráva** je délka (4 bajty, nejvyšší první) a JSON v UTF-8. Na každou otázku přijde jedna odpověď.

| otázka | odpověď |
| --- | --- |
| `{"op":"hello","token","device"}` | `{"is":"welcome","computer"}` |
| `{"op":"list","known"}` | `{"is":"same"}`, nebo `{"is":"list","digest","notes":[[id, otisk]]}` |
| `{"op":"get","ids"}` | `{"is":"notes","notes":[{"id","text","marks","modified","hash"}]}` |
| `{"op":"put","id","text","marks","modified","expect"}` | `{"is":"done","hash"}`, `{"is":"changed"}` |
| `{"op":"delete","id","expect"}` | `{"is":"done","hash":null}`, `{"is":"changed"}` |

Na cokoli může přijít `{"is":"refused","why"}`. `expect` je otisk podoby, ze které mobil vyšel. Když lístek
v počítači vypadá jinak, nic se nezapíše a přijde `changed`.

**Otisk** je SHA-256 z textu, nulového bajtu a seřazených řádků `start end Pero seed\n`. Pozice jsou ve znacích
Unicode, ne v jednotkách UTF-16.

**Hledání počítače**, když se mu změnila adresa: UDP na stejný port, `LISTEK?<prvních 16 znaků otisku>`.
Odpověď je `LISTEK!<těch 16 znaků>:<port>`.
