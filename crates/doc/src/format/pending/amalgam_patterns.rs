//! Amalgamate New-body ownership maps also accept Pattern feature ids. Their placement keys
//! combine the source feature, persistent pattern address and original seed identity, so
//! changing counts, exclusions or source places retains surviving occurrences. The same
//! embedded linked definition is shared with the source. No fields or defaults change;
//! older designs without these owners rebuild unchanged. The last release warns about the
//! newer format and preserves the ownership map it does not understand.
