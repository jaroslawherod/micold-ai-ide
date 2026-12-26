# Contract: the daemon's settings file

- **S1** A file of an earlier version loads. The kept keys have their stored values; a removed key is ignored whatever it holds.
- **S2** A removed key changes no behaviour: the values of FR-006 apply.
- **S3** The daemon's start does not write the file. Its next save writes it without the removed keys.
- **S4** A save keeps every top-level key the daemon does not know, and the keys #2492 owns.
- **S5** A file with a retired runtime key is refused as before, with the same text.
- **S6** An earlier version starts on a file this version saved; removed settings read as that version's defaults.
- **S7** A stateless daemon has no file; it starts as before.
