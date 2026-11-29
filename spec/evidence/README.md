# Evidence record, format 1.0

Status: settled, pending freeze. Text of 29 Nov 2026. Reviewers have answered every question the draft put to them; the answers are in this text, and section 15 records each decision. Two decisions made after the review and before the freeze, both on 29 Nov 2026, are in this text too: the record size limit (section 10.1) and which times are compared (section 6.2). Once frozen, a change needs the agreement of every party that reads or writes the format, and anything that is not an additive change is a new major version.

An evidence record describes one object discovered on a building network: a BACnet object, a Modbus register declared by a register map, and later points from other sources. It records what the source offered and nothing guessed. It is the only input to mapping: a mapper turns evidence records into proposed classes and equipment, so nothing in a record is inferred, normalised away or enriched.

The test vectors are in [`vectors/`](vectors), listed in [`vectors/manifest.json`](vectors/manifest.json). The Rust crate [`obm-evidence`](../../crates/obm-evidence) reads, checks and writes the format.

## 1. Terms

- **Writer**: software that produces records, usually a scanner on site.
- **Reader**: software that accepts records. A **validator** is a reader that only reports whether a record is valid.
- **Source**: the thing that offered the evidence: a BACnet device, or a Modbus device together with its register map.
- **Offered**: the source gave this value. For a Modbus source, a value declared by the register map counts as offered by the source.
- **Reviewers**: the parties that read or write this format and reviewed its draft. The **first receiving platform** is the first system built to receive records. Where this document says how that platform uses records, it records an intent, not a requirement on other readers.
- "Must", "must not" and "may" are requirements. A record that breaks a "must" that has a rule number in section 12 is invalid.
- Lengths of text are counted in bytes, never in characters (section 6.3).
- Key and field names are written `like_this`. Byte values are written in hexadecimal, `0x1B`.

A record carries no site and no organisation. Those come from whoever sent the record, as the transport around it establishes. A record is never trusted to say where it came from.

## 2. Format version and change rules

Every record has a `format` field: the text `obm-evidence/`, then a major version, a full stop and a minor version, for example `obm-evidence/1.0`. Each version number is `0` or a decimal number of one to three digits with no leading zero. This document defines version 1.0.

- **Major version.** A reader accepts a record only if it implements the record's major version. A breaking change (removing or renaming a field, changing a type, a limit or the meaning of a value, making an optional field required, adding a value to a closed set) is a new major version, with its own set of test vectors. A reader may implement more than one major version.
- **Minor version.** Within a major version a later minor version may only add: new optional fields, and new values in the sets marked *open* in this document. An addition must never change the meaning of any field that already exists, so a reader that ignores it still reads the record correctly, if less completely. Limits are never loosened or tightened in a minor version.
- **Unknown fields and values.** A reader implements one minor version, its *own minor*. A field name or an open-set value the reader does not know is:
  - an error (rules 17 and 18) when the record's minor version is less than or equal to the reader's own minor: such a record claims a version the reader knows fully, so the unknown name is a mistake, for example a misspelling;
  - **preserved** when the record's minor version is greater than the reader's own (a value of an open set added in a later minor version always matches `[a-z][a-z0-9_]{0,31}`; one that does not is an error whatever the version): the reader keeps the field or value exactly, writes it back unchanged when it stores or forwards the record, and gives it no meaning. It does not delete it, because a record that passes through an older reader must reach a newer one complete and with the same digest (section 11).
- A preserved field still obeys every rule of the canonical encoding and its limits (rules 1 to 12).
- **Relaying a later minor.** A reader that does not implement a record's minor version stores or forwards the record's bytes unchanged and must not edit the record: it cannot know whether an edit leaves the fields it preserved true. The `obm-evidence` crate refuses to write such a record unless it is, byte for byte, what it read, and `Record::is_relay_only` says whether a record is one.
- **Writers.** A writer writes the minor version it implements and never claims a later one.

The open sets are: source `kind`, reading `basis`, failure `reason` and Modbus `data_type`. Every other set is closed.

## 3. Identity

`point_id` is minted once, by the writer's point registry, the first time the point is seen. It is the prefix `pt_` followed by a ULID written in lower-case Crockford base 32, 29 characters in all:

- the prefix is exactly `pt_`, in lower case;
- then exactly 26 characters from `0123456789abcdefghjkmnpqrstvwxyz`, the Crockford base-32 alphabet in lower case, which has no `i`, `l`, `o` or `u`;
- the first of the 26 is `0` to `7`: 26 base-32 characters hold 130 bits and a ULID has 128, so the first character carries only the top 3 bits.

This is the only accepted form. A point id in upper case anywhere, with no prefix, another prefix or the prefix in upper case, with a letter outside the alphabet, with a first character above `7`, or with other than 26 characters after the prefix breaks rule 19. A writer that mints a ULID in its usual upper-case text writes it in lower case after the prefix. Readers compare point ids as bytes and never parse them or derive anything from them: not a time, not an order, not a site.

The point id is not the source reference. The source reference (section 7) says how to reach the object today: device, address, object or register. The point id says which point this is, and stays the same when:

- the object is renamed, or its description or units change;
- the device answers from a new address with the same device instance;
- a controller is replaced and a person confirms that the new object takes over the old point. The new record then carries the old point id with the new reference.

"The same object" across scans is therefore decided by the registry, not by the record. Two records with the same point id describe the same point even if their references differ. Two records with the same reference and different point ids can both be valid: for example two devices claiming one device instance, or an object retired and a new one created in its place. A reader must not merge records by reference, and must not mint, change or reuse a point id.

## 4. A record at a glance

The canonical form has no whitespace. Laid out for reading only, a small BACnet record is:

```text
{"first_seen":"2026-11-02T09:15:00.000Z",
 "format":"obm-evidence/1.0",
 "last_seen":"2026-11-02T09:45:00.000Z",
 "point_id":"pt_01jd3x4q8v2n6m5r7t9w0y1z2a",
 "properties":{"object_name":{"status":"offered","value":"AHU-1 SAT"},
               "units":{"status":"offered","value":62}},
 "source":{"device_instance":1201,"kind":"bacnet","mac":"c0000202bac0",
           "object_instance":3,"object_type":0}}
```

## 5. Top-level fields

| Field | Type | Required | Meaning | If a reader does not understand it |
| --- | --- | --- | --- | --- |
| `format` | Format text | yes | The format and version, section 2. | Unknown major: reject the record (rule 14). |
| `point_id` | Point id | yes | The point's identity, section 3. | Not applicable: the syntax is fixed. |
| `source` | Source | yes | Which kind of source offered the evidence, and where it is. Section 7. | Unknown kind: rule 18. |
| `first_seen` | Timestamp | yes | When the registry first saw this point: the time its point id was minted, as the writer's clock read at that moment. It does not change from scan to scan, even when that clock was wrong. It is compared with no other time (section 6.2). | — |
| `last_seen` | Timestamp | yes | The latest time the source answered for this object among the observations in this record, as the writer's clock read at that moment. It is compared with no other time: it may be before `first_seen`, and before the times of the sampling window (section 6.2). | — |
| `properties` | Properties | no | Descriptive properties as offered. Section 8. Absent: no properties were read; never empty (rule 30). | Unknown member: rule 17. |
| `stats` | Statistics | no | Value statistics over one sampling window. Section 9. Absent: the writer ran no sampling window for this point, a time of the window cannot be written as a timestamp (section 9), the value cannot be decoded (a Modbus value of more than one register whose map declares no word order, section 9), or the writer's data policy does not let it send statistics (section 6.4); a reader cannot tell these apart. A window in which no read returned a value is present, with `count` 0. | Unknown member: rule 17. |

## 6. Value types

### 6.1 Numbers

Every number in a record is a finite IEEE 754 binary64 value, written in the canonical number form of section 10.3.

- An **integer field** holds a whole number in the range given for it. Ranges never exceed 0 to 9007199254740991 (2^53 − 1), so every integer is exact in binary64 and in every common JSON library. A number that is not whole, or is outside the range, breaks rule 21.
- A **real field** holds any finite binary64 value. A BACnet REAL (binary32) is widened to binary64 exactly, so `21.3` read as a REAL is written `21.299999237060547`. A writer must not round it back to a shorter decimal: that would replace the value offered with a guess at what was meant.
- Negative zero is written `0` and reads as positive zero. It is the only value the encoding cannot carry, and no field gives the sign of zero a meaning.
- A reader reads number text as the nearest binary64 value, ties to even. Text that reads as infinity breaks rule 9, such as `1.7976931348623159e+308`. Text that reads as a finite value but is not that value's canonical text breaks rule 8: `1.7976931348623158e+308` reads as the largest value, whose text is `1.7976931348623157e+308`, and `1e-400` reads as zero, whose text is `0`.

Named integer types: **u8** is 0 to 255, **u16** is 0 to 65535, **u32** is 0 to 4294967295, **count** is 0 to 9007199254740991. **BACnet enumerated** is a u32.

### 6.2 Timestamp

A timestamp is UTC, in exactly this form, 24 characters: `YYYY-MM-DDTHH:MM:SS.sssZ`, for example `2026-11-02T09:15:00.000Z`. Every part has its fixed number of digits; the fraction always has three digits (milliseconds); the letters `T` and `Z` are upper case. The year is 1970 to 9999, the date must exist in the Gregorian calendar, hours are 00 to 23, minutes and seconds 00 to 59 (there is no leap second 60). There is no local time and no offset. Because the form is fixed, comparing two timestamps as text gives the order of the clock readings. A timestamp is the writer's clock, never the device's clock.

**A writer's clock can be wrong.** A writer that has just started may not have set its time yet, and a clock steps forwards or backwards when it is set. A timestamp says what the writer's clock read. It is evidence like the rest of the record, and a wrong clock does not make a record invalid. So this format orders two times only when both belong to one sampling window, where a writer can make the order hold whatever its clock does (section 9, rule 26). It orders no times taken in different scans, and it compares `first_seen` and `last_seen` with nothing: not with each other, and not with the sampling window or the sample times. `last_seen` is the latest answer among all the observations in the record, and a property read made after the window has ended is timed by a clock that may have stepped back since the last sample.

- **Writers.** A writer whose clock was wrong when it minted a point id keeps that `first_seen`, as section 5 requires, and goes on writing records for the point. It never holds a record back until its times agree, and never alters a time to make them agree. It takes the times of one sampling window from a monotonic clock, as section 9 sets out.
- **Readers.** A reader must not assume that `first_seen` is not after `last_seen`, that the samples of the window end at or before `last_seen`, that the times in the record of a later scan are after those of an earlier scan, or that any time in a record is near the time the record arrived. A difference of that kind is not an error: a reader must not reject a record for it, and must not correct a time in what it stores or forwards (section 13). A reader that needs to know which of two records of a point is the newer takes that from how the records reached it, which the transport or its own store establishes, not from these fields. A reader may show every time as written. It may also mark a record for a person as written by a clock that was probably wrong, for example when `first_seen` is after `last_seen`, or when its times are far from the time it arrived; the mark is the reader's own and changes nothing in the record.

### 6.3 Text

Text is anything a source offered as a string: names, descriptions, unit text, state text, vendor strings. Text from the field is untrusted data. It is carried, bounded and compared, and never interpreted (section 13).

Text is written in one of two forms:

- **String form**: a JSON string. It may hold any Unicode scalar value except the *forbidden characters*: U+0000 to U+0008, U+000B, U+000C, U+000E to U+001F, U+007F, U+0080 to U+009F, and the Unicode noncharacters (U+FDD0 to U+FDEF, and the last two code points of every plane: U+FFFE, U+FFFF, U+1FFFE, U+1FFFF and so on up to U+10FFFF), which I-JSON excludes. Tab (U+0009), line feed (U+000A) and carriage return (U+000D) are allowed. The empty string is allowed and means the source offered empty text.
- **Raw form**: an object `{"charset":N,"hex":"…"}`. `hex` is the bytes exactly as offered, as lower-case hexadecimal, two digits per byte. `charset` is a u8, the BACnet character set number from the CharacterString (0 UTF-8, 1 IBM/Microsoft DBCS, 2 JIS X 0208, 3 UCS-4, 4 UCS-2, 5 ISO 8859-1). It is required in a BACnet record and absent in a Modbus record, whose text has no character set and is read as UTF-8; for an extension kind or a kind of a later minor version it is optional, and absent means UTF-8 (rule 23).

The string form must be used whenever it can carry the text exactly, so that each offered text has one encoding. That is, the raw form is invalid (rule 23) when the bytes decode, under their character set, to Unicode scalar values with no forbidden character. The decodings a validator checks are: charset 0 or absent, UTF-8; charset 3, UCS-4 big-endian; charset 4, UCS-2 big-endian, where a code unit from 0xD800 to 0xDFFF does not decode; charset 5, ISO 8859-1 (each byte is the code point of the same number). Charsets 1 and 2, and numbers above 5, are always carried in raw form, because decoding them needs code pages this format does not fix. A writer must not replace, drop or escape characters to make text fit the string form.

Each text field has a **bound** in bytes, which applies to the form written: the length in UTF-8 of the string form, or the number of offered bytes in the raw form. The writer chooses the form first, as above, and then checks the bound. So an ISO 8859-1 text of 200 accented letters is 400 bytes in the string form, and is over a bound of 256 even though it was offered as 200 bytes. A value over its bound breaks rule 22. A writer that is offered such a value records the reading as failed with reason `too_long` and `length` the length of the form it would have written, in the same unit (section 6.4); it never truncates.

### 6.4 Reading: offered, not offered, failed, withheld

Every property in `properties` and in a source's `device` block is a **reading**: an object whose `status` (a closed set) says what happened when the writer asked the source for it. The difference between the cases is itself evidence.

Every reading has `status`, which is required. The other members depend on it:

| `status` | Other members | Meaning |
| --- | --- | --- |
| `offered` | `value` (required): the value, of the property's type | The source offered this value. An empty string or empty list is an offered value. |
| `not_offered` | `basis` (required) | The source shows that it has no such property. |
| `failed` | `reason` (required); `class`, `code`, `length` as below | The writer asked and got no usable value. It says nothing about whether the property exists. |
| `withheld` | none that this version defines | The writer read the property and holds the value back under its data policy. The property exists and was readable. |

When the key is absent altogether, the writer did not ask, or its policy does not let it say that the property exists (below). That is no evidence either way.

`withheld` is for a value the writer has but may not send, such as a name under a site's rule that names stay on site. A withheld reading has `status` and no other member this version defines: no `value`, `basis`, `reason`, `class`, `code` or `length` (rule 25). A record of a later minor version may carry members of its own on a withheld reading, and a reader of this version preserves them like any other (section 2). A property under a withholding policy is recorded as `withheld` whenever the read gave a value, even one over its bound or of an unexpected type, because `too_long` with its `length`, or `unexpected_type`, would reveal something about what the policy hides; it is `failed` only when the read gave no value. It differs from the other cases: an absent key says nothing about the property; `not_offered` says the property does not exist; `failed` says the read gave no usable value, and nothing about whether the property exists; `withheld` says the property exists and the read gave a value, which the record does not carry. Any reading in `properties` or in a `device` block may be withheld, and none is exempt. The fields a record cannot do without, `point_id`, `source` and the times, are not readings and cannot be withheld, and a record whose readings are all withheld still says which properties exist. A list reading such as `state_text` is withheld whole; format 1.0 cannot withhold one item of a list. A reader of this version keeps a withheld reading as it is, and treats it as evidence that the property exists, with no value. A writer whose policy does not let it say that the property exists leaves the key out.

Withholding applies to readings only. Statistics are not readings and are not affected by a withheld reading, even one of the same point: `stats` carry no text, only times, counts and numbers. Format 1.0 has no way to withhold part of the statistics. A writer whose policy does not let it send them leaves `stats` out (section 5).

`basis` (an open set) says how the source showed the property is missing:

| `basis` | Meaning |
| --- | --- |
| `unknown_property` | BACnet: the device answered the read with error class `property` (2), error code `unknown-property` (32). |
| `property_list` | BACnet: the property is not in the object's `Property_List`. |
| `register_map` | Modbus: the register map declares no such property for the point. |
| `device_identification` | Modbus: the device's Read Device Identification answer has no such object. |
| `source` | An extension kind, or a kind of a later minor version, said so in its own way. |

A basis must fit the source kind (rule 25): `unknown_property` and `property_list` only in a BACnet record, `register_map` and `device_identification` only in a Modbus record, `source` in neither. A record of an extension kind or a kind of a later minor version may use any basis.

`reason` (an open set) says why a read failed:

| `reason` | Meaning | Members |
| --- | --- | --- |
| `timeout` | No answer in the time allowed. | — |
| `error` | The source answered with an error. | BACnet source: `class` and `code` required (the error class and error code). Modbus source: `code` required (the exception code), `class` absent. Other kinds: both optional. |
| `reject` | BACnet reject; never in a Modbus record. | `code` required: the reject reason. |
| `abort` | BACnet abort; never in a Modbus record. | `code` required: the abort reason. |
| `too_long` | The value is over this format's bound. | `length` optional. For text: the length of the form the writer would have written (section 6.3). For a list over 256 items: the number of items. For a list with an item over its bound: absent, since the whole reading fails. |
| `undecodable` | The answer could not be decoded. | — |
| `unexpected_type` | The answer decoded but had a data type other than this format expects for the property, such as a REAL for `units`. | — |
| `other` | Any other failure. | — |

`class` is a u16, `code` a u16, `length` a count. `class` is present only with `error`, and `length` only with `too_long` (rule 25). The error `property` / `unknown-property` is never a failure: a writer must record it as `not_offered` with basis `unknown_property`, and in a BACnet record a failed reading with `class` 2 and `code` 32 breaks rule 25 whatever its `reason`, including a reason of a later minor version. For an extension kind the numbers have no BACnet meaning and the rule does not apply. A reason of a later minor version may otherwise carry any of `class`, `code` and `length`.

A reader that meets an unknown `basis` or `reason` in a newer minor version (section 2) treats the reading as not offered or failed respectively, for an unknown reason.

## 7. Source

`source` is a tagged union. Its `kind` (an open set) selects the members:

| `kind` | Section |
| --- | --- |
| `bacnet` | 7.1 |
| `modbus` | 7.2 |
| `x-` followed by 1 to 30 characters from `a-z`, `0-9`, `_` and `-`, the first a letter or digit | 7.3, extension |

Every member of a source is evidence: how the object was reached, or what the source said about itself. Nothing in a source is derived from names or from another table.

### 7.1 BACnet

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `kind` | `"bacnet"` | yes | |
| `device_instance` | integer 0 to 4194302 | yes | The device object instance the device answered with. 4194303 is the wildcard and is never a real instance. |
| `network` | integer 1 to 65534 | no | The source network number in the answer, when the answer was routed. Absent: the device answered on the network the writer is attached to, and the answer carried no network number. A writer never fills it in from a router table or from configuration. |
| `mac` | hex, 1 to 18 bytes | yes | The MAC address the answer came from, as lower-case hexadecimal (rule 24): the source address of the routed answer, or the data link source address on the local network. For BACnet/IP it is the four address bytes and two port bytes. When an answer from the local network arrived forwarded by a BBMD (a BVLC Forwarded-NPDU), it is the originating device's address carried in the forwarded message, not the BBMD's: that address names the device, and stays the same whichever BBMD forwarded the answer. A routed answer keeps the network-layer source address, even when a BBMD forwarded it. |
| `object_type` | integer 0 to 1023 | yes | The object type from the object identifier. Types 128 and above are vendor-defined; a reader keeps the number and does not guess. |
| `object_instance` | integer 0 to 4194302 | yes | The object instance from the object identifier. |
| `device` | object of readings | no | Facts the device object offered about itself. Never empty (rule 30). |

The object type is part of the object identifier, so it lives here and is not repeated as a property.

Readings in a BACnet `device` block, each optional, each the BACnet device object property of the same meaning:

| Field | Type of `value` | Bound | Why a mapper needs it |
| --- | --- | --- | --- |
| `object_name` | Text | 1024 | Device names often name the equipment the controller serves. |
| `description` | Text | 4096 | Same. |
| `location` | Text | 4096 | Locates equipment in the building. |
| `vendor_identifier` | u16 | | Names the vendor and so the naming dialect. |
| `vendor_name` | Text | 256 | Same, as the device spells it. |
| `model_name` | Text | 256 | A controller model often implies an equipment type. |
| `firmware_revision` | Text | 256 | Naming and units habits change between firmware releases. |
| `application_software_version` | Text | 256 | The control program, which often names the application, such as a VAV sequence. |
| `database_revision` | u32 | | Which version of the device's object database the record describes. A changed revision is how a writer knows to read the objects again. |

### 7.2 Modbus

A Modbus point is a register, or a run of registers, that a register map declares. The register map is a signed file that names each point, its layout and its meaning. The record carries the map's declarations unchanged, and says which map they came from.

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `kind` | `"modbus"` | yes | |
| `endpoint` | identifier, 1 to 255 characters | yes | The TCP endpoint the writer used, as configured, for example `192.0.2.10:502`. For a serial device behind a gateway it is the gateway. Opaque: never parsed. |
| `unit_id` | u8 | yes | The unit identifier the request was addressed to. |
| `register_kind` | closed set: `coil`, `discrete_input`, `input_register`, `holding_register` | yes | The Modbus data table. |
| `address` | integer 0 to 65535 | yes | The protocol address of the first coil or register, counted from 0 as sent on the wire. A map that writes addresses as reference numbers (such as 40001) is converted by the map's own declared convention; the record always holds the wire address. |
| `count` | integer 1 to 125 | yes | The number of coils or registers the point spans. |
| `data_type` | open set: `bool`, `int16`, `uint16`, `int32`, `uint32`, `int64`, `uint64`, `float32`, `float64` | yes | How the map declares the registers are decoded. Floats are IEEE 754. |
| `word_order` | closed set: `high_first`, `low_first` | no | Order of the 16-bit registers in a value, as the map declares. Absent: the map declares none. |
| `byte_order` | closed set: `high_first`, `low_first` | no | Order of the two bytes in each register, as the map declares. Absent: the map declares none. |
| `scale` | real | no | The map's declared multiplier: any finite binary64, including 0 and negative values. Absent: the map declares none. |
| `offset` | real | no | The map's declared offset, added after `scale`: any finite binary64. Absent: the map declares none. |
| `map` | object | yes | Which register map declared the point: see below. |
| `device` | object of readings | no | What the device said about itself through Read Device Identification. Never empty (rule 30). |

An absent `word_order` or `byte_order` is a fact about the map, not a default: a writer never fills one in, and the record never says more than the map. Decoding is another matter. The Modbus protocol itself sends the two bytes of a register high byte first, so a register whose map declares no byte order is decoded in that order. The protocol fixes no order of registers within a value, so a value of more than one register whose map declares no word order cannot be decoded, and has no statistics (section 9). Layout rules (rule 27), which check only what is present: `coil` and `discrete_input` have `data_type` `bool` and `count` 1, and never `word_order` or `byte_order`. Registers are never `bool`; 16-bit types have `count` 1, 32-bit types `count` 2, 64-bit types `count` 4. `word_order` appears only when `count` is greater than 1. For a `data_type` of a later minor version, only the `word_order` and `byte_order` rules are checked.

**Scaled values.** Statistics hold raw values; `scale` and `offset` say how the map turns them into its units. The numbers in `properties` are already in the map's units and are not scaled (section 8). A reader that wants a raw value *r* in the map's units, where *r* is the `min`, `max` or `mean` of the statistics, computes *r* × `scale` + `offset` in binary64 arithmetic: first the product, rounded to the nearest binary64, ties to even, then the sum, rounded the same way. They are two operations, never fused into one and never carried out at higher precision, so two readers get the same bits from the same record. An absent `scale` counts as 1 and an absent `offset` as 0, so with both absent the value is *r*. If the product or the sum is not finite, there is no scaled value, and a reader shows the raw value with the scale and offset instead. A `scale` of 0 is carried as the map declares it, and maps every value to `offset`.

`map` members:

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `sha256` | hex, exactly 32 bytes | yes | The SHA-256 of the register map file's bytes. This is the map's identity. |
| `id` | identifier, 1 to 128 characters | no | The map's name in its library, as the map states it. |
| `point` | identifier, 1 to 128 characters | no | The map's own key for this point. Across scans, the same `endpoint`, `unit_id` and map `point` is the best sign of the same object; the registry still decides (section 3). |

Readings in a Modbus `device` block, each optional, each Text with bound 256, from the Read Device Identification objects of the same name: `vendor_name` (object 0), `product_code` (1), `revision` (2, MajorMinorRevision), `product_name` (4), `model_name` (5).

For a Modbus source, `properties` hold what the register map declares for the point, recorded as `offered`, or as `withheld` under the writer's data policy (section 6.4). A property the map has no entry for is `not_offered` with basis `register_map`, or absent. An object missing from the device's identification answer is `not_offered` with basis `device_identification`. Whether the map declares a point writable is not in format 1.0 (section 14).

### 7.3 Extension kinds

A kind that starts with `x-` is an extension: a source this major version does not define, used before a later minor version defines it. Its members are any fields allowed by the canonical encoding and its limits. This version gives them no meaning: a reader must preserve them and must not use them as evidence. A mapper may still use the record's `properties` and `stats`, which keep the meanings defined here. When a later minor version defines a source, it gets a kind without the `x-` prefix.

A kind without the prefix that the reader does not know follows section 2: an error in a record of the reader's own minor or lower (rule 18), preserved as an opaque source in a record of a later minor.

## 8. Properties

Each property is optional and is a reading (section 6.4). The table gives the type of `value` when offered. The names are BACnet's; for a Modbus source the same names carry what the register map declares.

| Field | Type of `value` | Bound | Meaning, as offered | Why a mapper needs it |
| --- | --- | --- | --- | --- |
| `object_name` | Text | 1024 | `Object_Name`; the map's point name. | The main clue to what the point is. |
| `description` | Text | 4096 | `Description`; the map's description. | Often fuller than the name. |
| `device_type` | Text | 256 | `Device_Type`: the physical device the object stands for, such as a sensor model. | Separates a sensor from a setpoint and names the medium. |
| `profile_name` | Text | 256 | `Profile_Name`. | A vendor profile often names the application. |
| `units` | BACnet enumerated (u32) | | `Units`, the engineering units number exactly as offered. | Limits the candidate classes. The record never converts it, and never fills it from text. |
| `units_text` | Text | 256 | Unit text as the source offered it: the map's unit text, or a vendor property. A writer never derives it from `units`. | The only unit evidence for sources without unit numbers. |
| `inactive_text` | Text | 256 | `Inactive_Text` of a binary object. | Names what the two states mean, such as "Off" and "On". |
| `active_text` | Text | 256 | `Active_Text` of a binary object. | Same. |
| `state_text` | list of Text, at most 256 items | 256 each | `State_Text` of a multistate object, in order: item 1 of the list is state 1. | Names the states, such as "Occupied". |
| `number_of_states` | u32 | | `Number_Of_States`. | Checks the state text and the histogram. |
| `min_present_value` | real | | `Min_Pres_Value`; the map's declared minimum. | A declared range separates, for example, a percentage from a temperature. |
| `max_present_value` | real | | `Max_Pres_Value`; the map's declared maximum. | Same. |
| `cov_increment` | real | | `COV_Increment`. | The resolution the installer thought mattered, which hints at the quantity. |
| `relinquish_default` | real | | `Relinquish_Default`, as a number: a binary value is 0 (inactive) or 1 (active), a multistate value is its state number. | Sets a command or setpoint apart from a sensor. |
| `priority_array` | u32 | | BACnet `Priority_Array`, as observed, by one procedure: read array index 0, which is the number of entries; if that read fails, read the whole array and count its entries; record the reading as failed only if both fail, with the second failure. Not offered when the object shows it has none. An `unknown-property` answer to either read is such a showing, never a failure (section 6.4): the reading is `not_offered` with basis `unknown_property`, and after that answer to the first read the writer makes no second read. The value is 16 for a conforming device, so the reading mainly records whether there is a priority array. The entries are not carried. Never in a Modbus record (rule 25). | Outputs and commandable values have one; inputs do not. |
| `out_of_service` | boolean | | `Out_Of_Service`, as read when the properties were read. | A point out of service may carry a forced value, which weakens its statistics. |
| `reliability` | BACnet enumerated (u32) | | `Reliability`, as read when the properties were read. | Same, for a point the device reports as faulty. |

For a Modbus source, the numbers in `properties` are the map's numbers unchanged, in the map's units: `min_present_value`, `max_present_value`, `cov_increment` and `relinquish_default` are as the map declares them, and `scale` and `offset` are not applied to them; `cov_increment` is a difference in those units, not a value (section 9). `units` and `reliability` are enumeration numbers and `number_of_states` is a count; they are never scaled, for any source. (`priority_array` is never in a Modbus record, and `out_of_service` is a boolean.)

The record leaves out what is not evidence for mapping: present values (statistics cover them), the entries of a priority array, alarm limits, event and notification settings, and every property the source did not offer. No property is constrained by object type: a device that offers `state_text` on an analog object is recorded as offering it.

A list of Text is a JSON array whose items are each in string or raw form. A list over 256 items, or with any item over its bound, is never written: the writer records the whole reading as failed with `too_long`.

## 9. Value statistics

`stats` summarises the values a writer sampled during one window, normally a short baseline read during a scan. It covers that window only: a later scan writes new statistics, it does not add to old ones. All counts are exact counts, never ratios.

A **sample** is one read the writer made of the present value during the window that returned a value. A value that arrived unasked, such as a change-of-value notification, is not a sample, so the counts mean the same whatever a writer subscribes to. A read that returned no value counts in `failed`.

A sample is **numeric** when its value is a finite number: a BACnet REAL, Double, Unsigned, Integer or Enumerated value (a binary state is 0 or 1, a boolean `false` is 0 and `true` 1), or a Modbus value decoded as the map declares it. Modbus statistics are over that raw decoded value, before `scale` and `offset`: it is what the source offered, it is exact, and the record already carries the scale and offset. A NaN or infinite REAL, a null, or a value of another type (such as text) is not numeric. A numeric value that binary64 cannot hold exactly, such as a 64-bit integer above 2^53, counts as numeric: `min`, `max` and `mean` hold the nearest binary64 value, ties to even, while `changes` and `distinct` compare the values exactly as the source gave them.

Two samples are **equal** when both are numeric and equal as numbers (0 equals −0), or both are non-numeric with the same data type and the same value: every NaN equals every NaN, infinities of the same sign are equal, nulls are equal, text is equal when its bytes and character set are equal, and any other type is equal when its encoding as the source sent it (for BACnet, the application-tagged encoding) is the same bytes. A numeric and a non-numeric sample are never equal.

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `window_start` | Timestamp | yes | When the window started. |
| `window_end` | Timestamp | yes | When it ended. Not before `window_start`. |
| `count` | count | yes | Number of samples. |
| `failed` | count | yes | Number of reads in the window that returned no value. |
| `non_numeric` | count | yes | Number of samples that were not numeric. At most `count`. |
| `first` | Timestamp | when `count` ≥ 1 | Time of the first sample. |
| `last` | Timestamp | when `count` ≥ 1 | Time of the last sample. |
| `changes` | count | when `count` ≥ 1 | Number of samples not equal to the sample before them. |
| `min` | real | when numeric samples ≥ 1 | The smallest numeric sample. |
| `max` | real | when numeric samples ≥ 1 | The largest numeric sample. Not less than `min`. |
| `mean` | real | when numeric samples ≥ 1 | The writer's computed arithmetic mean of the numeric samples, which the writer clamps into `min` to `max`. If the computation gives a value that is not finite (for example when large samples overflow while being added), the writer writes `max` for +∞ and `min` for −∞ or NaN. |
| `distinct` | count | when numeric samples ≥ 1 | Number of distinct numeric values. |
| `histogram` | list of entries, at most 256 | see below | How many samples had each state. |
| `flagged` | object | no | BACnet: how many samples had each status flag set. Never in a Modbus record (rule 28). |

"Numeric samples" is `count` − `non_numeric`. Fields marked "when" are present exactly when the condition holds. Then (rule 28):

- `changes` is at most `count` − 1, and at least `distinct` − 1, plus 1 more when there are both numeric and non-numeric samples, since every value after the first needs a change to reach it;
- `distinct` is from 1 to the number of numeric samples, and when it is 1, `min` equals `max`;
- `min` ≤ `mean` ≤ `max`.

`mean` is not reproducible: two writers that see the same samples may differ in its last bits, because the result depends on how they add. A reader checks only that it lies in `min` to `max`, and must not compare it across writers. The digest covers the bytes as written, so two such records have different digests.

Whether there is a histogram depends on the point:

- **Required** for a **discrete point**: a BACnet object of type 3, 4 or 5 (binary input, output, value), 13, 14 or 19 (multistate input, output, value), 21 (life safety point), 22 (life safety zone), 28 (load control), 30 (access door) or 55 (binary lighting output), or a Modbus coil or discrete input of a data type this version defines (that is, `bool`). On a discrete point a numeric sample that is not a whole number from 0 to 4294967295 (such as a binary value read as the REAL 0.5, or a multistate value of −1) counts as non-numeric, so `min` and `max` are always state numbers (rule 28). `histogram` is present exactly when there is at least one numeric sample and `distinct` is at most 256.
- **Never** for BACnet object types 0, 1 and 2 (analog input, output, value) or for a Modbus register of a data type this version defines.
- **Optional** for every other BACnet object type, for a Modbus coil, discrete input or register of a `data_type` of a later minor version, for an extension kind and for a kind of a later minor version: a writer may write one when there is a numeric sample and every numeric sample is a whole number from 0 to 4294967295, and it is checked like any other.

A histogram entry is `{"count":N,"state":S}`, and both members are required: `state` a u32, `count` a count. Entries are in strictly ascending order of `state`; each `count` is at least 1; their counts add up to the number of numeric samples; there are `distinct` entries; and the first and last `state` equal `min` and `max` (rule 29).

A state number is recorded as observed, whether or not the point defines that state: state 0 on a multistate point, or a value of 2 or more on a binary point, is a state number like any other, counted in `min`, `max`, `distinct` and the histogram. The record reports what the device said. Such a state has no text in `state_text`, `inactive_text` or `active_text`, and a writer does not make one up.

`flagged` has four members, all required, each a count no greater than `count`: `in_alarm`, `fault`, `overridden`, `out_of_service`, counting samples whose `Status_Flags` had that flag set. The `Status_Flags` of a sample is the one read in the same request as its present value. `flagged` is present only when the writer read `Status_Flags` with every sample. Status flags are BACnet's, so a Modbus record never has `flagged` (rule 28), as it never has `priority_array` (rule 25); a record of an extension kind or of a kind of a later minor version may.

Modbus statistics in the record stay raw. A reader that shows them in the map's units scales `min`, `max` and `mean` by the arithmetic of section 7.2, `mean` exactly like the other two. Rounding never reverses an order, so when all three scaled values exist (are finite), the scaled `mean` lies between the scaled `min` and `max`, inclusive. A negative `scale` reverses the order: the scaled `min` is then not smaller than the scaled `max` (rounding can make them equal), and a reader shows them swapped. Counts, times, histogram states and histogram counts are never scaled. A Modbus point's declared numbers in `properties` are in the map's units (section 8) and are never scaled or unscaled. To compare `min_present_value`, `max_present_value` or `relinquish_default` with the statistics, a reader scales the statistics first, by the arithmetic of section 7.2. `cov_increment` is a difference, not a value: to compare it with a difference of raw values, such as `max` − `min`, a reader multiplies the raw difference by the absolute value of `scale` (1 when `scale` is absent) and does not add `offset`, which cancels in a difference.

For a Modbus register, decoding a value of more than one register needs a word order. When `count` is greater than 1 and the map declares no `word_order`, there are no statistics: `stats` is absent (rule 28), because decoding with either order would be a guess. This holds for a window with no samples too, so that whether a point may have statistics depends only on what its map declares, not on how its reads went. A missing `byte_order` does not stop statistics: the register is decoded high byte first, the protocol's own order (section 7.2). The rule applies only to the data types this version defines; for a `data_type` of a later minor version it is not checked, as for the layout rules.

**The times of a window.** `window_start`, `first`, `last` and `window_end` are the times of one sampling window and must be in that order: `window_start` ≤ `first` ≤ `last` ≤ `window_end`, and `window_start` ≤ `window_end` when there are no samples (rule 26). Equal times are in order: a window may start and end in the same millisecond, and `first` may equal `last`. No time of the window is compared with `first_seen` or with `last_seen`, and no time is compared with a time of another scan (section 6.2).

A writer makes the order inside a window hold by construction, and does not read its wall clock for each time. When the window starts it reads the wall clock once, which gives `window_start`, and at the same moment reads a monotonic clock: one that never runs backwards and does not move when the wall clock is set. Every later time of the window (`first`, `last`, `window_end`) is `window_start` plus the time that has passed on the monotonic clock since that first reading, rounded down to a whole millisecond. The readings are taken in the order the events happen, so they never decrease, and rounding down keeps their order. A wall clock that steps during the window therefore cannot put its times out of order. If the wall clock was wrong when the window started, all four times are wrong by the same amount, and their order and the time between them are still right. A window is timed from one first reading: a writer that loses its monotonic clock during a window, for example because it restarts, ends the window there or drops it, and does not join two runs into one window.

Two cases follow from this. When the latest answer among a record's observations is a sample of the window, `last_seen` is the time the writer wrote for that sample, derived as above, so it equals `last`; the writer does not read the wall clock again for it. And a derived time of a window that falls after the last time a timestamp can carry (section 6.2), as when the wall clock read a time near the end of the year 9999 when the window started, cannot be written: the writer then writes no statistics for that window and leaves `stats` out (section 5). The samples of that window are then not among the observations in the record, so `last_seen` is the time of the latest answer among the record's other observations. A record whose `first_seen` or `last_seen` cannot be written as a timestamp, because the clock read a time outside the range of section 6.2 or because no other observation is left to give a `last_seen`, is not written.

## 10. Canonical encoding

A record is exchanged, stored and hashed in one form only: the canonical encoding below. A reader rejects any other form of the same record. There is no lenient form; this is what makes the digest well defined and lets two independent implementations agree byte for byte.

### 10.1 Bytes and structure

- A record is UTF-8 without a byte order mark: one JSON object (RFC 8259), with nothing before or after it, not even a line feed.
- No whitespace outside strings.
- The members of every object, at every depth, are in strictly ascending order of their keys, comparing the keys' UTF-8 bytes. No object has two members with the same key.
- Keys match `[a-z][a-z0-9_]{0,63}`.
- `null` appears only inside preserved fields (section 2). Booleans are `true` and `false`.
- Limits, which also bound preserved fields: the whole record at most 245760 bytes (240 KiB); nesting at most 8 levels (the record object is level 1; an array or object inside it is level 2); an object at most 64 members; an array at most 256 items; a string's value (after its escapes are read) at most 8192 bytes of UTF-8.

**Why 245760 bytes.** The limit is set so that a record always fits in one message of a transport whose messages carry at most 255 KiB (261120 bytes), with 15 KiB (15360 bytes) left for whatever the transport wraps around the record. That is the room left when the transport carries the record's bytes unchanged. A transport that re-encodes the record, for example as base64 or as a string inside a JSON document, needs more room, and this reasoning does not cover it. A record that fits is never split, and there is no second way to deliver a large one.

The limit cuts off no record made of the fields this version defines. The largest valid record whose `format` is `obm-evidence/1.0` and whose source is `bacnet` or `modbus` is 184844 bytes, and the vector `valid/largest-defined-record.json` is that record. It is a BACnet record with every optional member present, and:

- every text at its bound, in raw form with a three-digit `charset`: the longest form, since each byte takes two hex digits;
- 256 state texts of 256 bytes each, whose reading alone is 137502 bytes;
- every reading that is not a text recorded as failed with `too_long` and the largest `length`, which is longer than any offered number and any other failure;
- a histogram of 256 entries with ten-digit states, with `non_numeric` and the entries' counts sharing the largest `count` so that they have the most digits between them;
- every other number at its longest text.

The largest Modbus record of format 1.0 is 163799 bytes: a discrete input of type `bool`, the kind of Modbus point that has a histogram, with an `endpoint`, a map `id` and a map `point` made of characters that are written as two bytes, and `scale` and `offset` at the longest text of a number. It is smaller than the BACnet record for four reasons: its `device` block holds less text (five texts of 256 bytes, against 10240 bytes of text in a BACnet `device` block); its raw forms carry no `charset`; it has no `flagged`; and it has no `priority_array`.

The 60916 bytes between the largest record and the limit are what a later minor version can add to it. A record of a later minor version can be longer than 184844 bytes even with no new member: its `format` text can be longer, and a value added to an open set, such as a failure `reason`, can be longer than the values defined here. It is bounded by the same limit. A record with an extension source (section 7.3) or with preserved fields is valid up to the limit and no further. The limit is not raised in a later minor version (section 2), so a field added later must fit under 245760 bytes together with everything else a record may carry.

### 10.2 Strings

A string is written with these escapes only: `\"` for U+0022, `\\` for U+005C, `\t` for U+0009, `\n` for U+000A and `\r` for U+000D. Every other character is written as itself in UTF-8. So `\/`, `\b`, `\f` and every `\u` escape are not canonical (rule 7). No string, anywhere in a record, holds a forbidden character (section 6.3). Field names, kinds, set values and identifiers are restricted further where they are defined.

An **identifier** is ASCII from `!` to `~` (0x21 to 0x7E), within the length given for its field. **Hex** is an even number of characters from `0-9a-f`.

### 10.3 Numbers

A number is written as the shortest decimal that reads back as the same binary64 value, laid out as ECMAScript's `Number.prototype.toString` lays it out (the same form RFC 8785 uses). Precisely, for a finite value *v*:

1. If *v* is zero (positive or negative), write `0`.
2. If *v* is negative, write `-` and continue with −*v*.
3. Let *k* ≥ 1, *n* and *s* be integers such that *s* has exactly *k* decimal digits and does not end in 0, *s* × 10^(*n* − *k*) reads back as *v* under round-to-nearest, ties-to-even, and *k* is as small as possible. If more than one *s* qualifies, take the one for which *s* × 10^(*n* − *k*) is closest to *v*; if two are equally close, the even one.
4. If *k* ≤ *n* ≤ 21: the *k* digits of *s*, then *n* − *k* zeros. (`1500`; `1e20` is written `100000000000000000000`.)
5. If 0 < *n* ≤ 21: the first *n* digits of *s*, `.`, the other *k* − *n* digits. (`21.5`)
6. If −6 < *n* ≤ 0: `0.`, then −*n* zeros, then the digits of *s*. (`0.000001`)
7. Otherwise, with *e* = *n* − 1 written in decimal with no leading zeros, and its sign `+` or `-` always written: if *k* = 1, the digit, `e`, the sign and *e* (`1e+21`, `5e-324`); if *k* > 1, the first digit, `.`, the other digits, `e`, the sign and *e* (`1.7976931348623157e+308`).

The text `-0`, `1.0`, `1E3`, `1e3`, `0.10` and `+1` are therefore not canonical. JSON cannot write NaN or infinity. A reader reads number text as the nearest binary64 value, ties to even (section 6.1): text whose value rounds to infinity, such as `1e400`, breaks rule 9, and text that rounds to a value whose canonical text it is not, including any text that rounds to zero other than `0`, breaks rule 8.

Step 3 is where implementations go wrong. The nearest decimal of *k* digits is not always the one that reads back: at a power of two the binary64 values below are twice as close as those above, so the decimal one unit above can read back when the nearest, below, does not. For 2^-24 the answer is `5.960464477539063e-8`, not the 17-digit `5.9604644775390625e-8`. Ties are real too: 2^-25 is exactly halfway between two 17-digit decimals and is written `2.9802322387695312e-8`. The vectors include these, and [`vectors/powers-of-two.json`](vectors/powers-of-two.json) gives the text of every power of two.

### 10.4 Order of fields in this document

Tables in this document list fields in the order that reads best. The canonical order is always the sorted order of 10.1, whatever the tables say.

### 10.5 Relation to RFC 8785

Every valid record is also canonical under RFC 8785 (the JSON Canonicalization Scheme), so a team can check its writer with any RFC 8785 library: parse the record and canonicalise it, and the bytes must not change. This holds because keys are ASCII, so sorting by bytes and sorting by UTF-16 code units agree; the escapes here are the ones RFC 8785 uses for the characters a record may hold (the others are forbidden characters); the noncharacters that I-JSON excludes are forbidden characters here; and the number layout is the same. The converse does not hold: RFC 8785 accepts whitespace-free JSON that breaks the other rules here. [`generator/check_rfc8785.py`](generator/check_rfc8785.py) is an independent RFC 8785 serializer, standard library only, that checks every valid vector and every power of two this way. It shares no code with the generator or the crate, and finds the digits of each number by exact rational arithmetic from the value's bits rather than from any library's float formatting.

## 11. Digest

The digest of a record is the text `obm:evidence1:` followed by the SHA-256 of its canonical bytes as 64 lower-case hexadecimal digits. The `1` is the major version. A record written back by a conforming reader keeps its digest: a reader of the record's own minor version or later writes the same canonical bytes, and an older reader forwards the bytes unchanged (section 2). The vectors' manifest gives the digest of each valid vector.

## 12. Validation rules

Conformance is accept or reject: a reader conforms when it accepts every record that breaks none of these rules and rejects every record that breaks one. When it rejects, it reports a rule by number and name. That report is informative, not part of conformance, since a record can break more than one rule. So that implementations usually agree, checks are made in this order, and the first rule broken is reported:

1. The length (rule 1), then the UTF-8 (rule 2).
2. The JSON, read from the first byte to the last, reporting the first problem met (rules 3 to 12). At one position the JSON grammar comes first: `\x` is not a JSON escape, so it breaks rule 3, while `\/` is a JSON escape that is not canonical, so it breaks rule 7. The string limit of rule 11 is met here, before any field's own bound. At one key the checks run in this order: the key's own string (rules 3, 7, 10 and 11, as for any string), its name (12), whether it repeats an earlier key of the same object (5), its order against the key before it (6), and then the limit of 64 members (11), all before its value is read.
3. `format` (rules 13 and 14).
4. The fields, object by object from the top. The members of an object are visited in the order of this document's table for that object (not in sorted key order): the record in section 5; a BACnet source and its `device` block in 7.1; a Modbus source, its `map` and its `device` block in 7.2; `properties` in 8; `stats` in 9, and `flagged` in the order `in_alarm`, `fault`, `overridden`, `out_of_service`; a histogram entry as `count`, `state`; a reading as `status`, `value`, `basis`, `reason`, `class`, `code`, `length`, whatever its status, so a member that a `withheld` reading must not have is still checked for its type and value before rule 25; a raw form as `charset`, `hex`. Within an object:
   1. `properties` or a `device` block with no members breaks rule 30 as soon as it is reached. Any other empty object this document defines (a reading, `source`, `stats`, `map`, `flagged`, a histogram entry or a raw form) lacks a required member, and breaks rule 15 at that member in the next step;
   2. each member in turn: its presence (15), its JSON type (16), then its value (18 to 24), reading a nested object completely when it is reached. A raw form's `hex` is checked here only for presence and type: what it holds is checked in step 4;
   3. members this version does not define (17);
   4. the rules between the object's members and the source kind: 25 for a reading or for `properties`; 27 for a Modbus source; for a raw form, its bound (22, the bound compared with half the length of `hex` in bytes of UTF-8, rounded up, whatever characters `hex` holds) and then the raw-form rules (23): the hex itself, then `charset` against the source kind, then whether the string form could carry the text; for `stats`, 26, then 28, then 29, where each pair of times of rule 26 is checked on its own, so a sample time is checked against the window even when the other sample time is missing.
5. The rules between objects: rule 28 for statistics of a Modbus value of more than one register whose map declares no word order, which is not checked for a `data_type` of a later minor version.

So a misspelled required field breaks rule 15, not 17; an offered reading with no `value` and an unknown member breaks 17, not 25; and these cases are settled, each with a vector:

| Input | Reported | Also breaks |
| --- | --- | --- |
| A reading with no `status` | 15 | |
| A raw form with no `hex` | 15 | |
| An empty reading, `source` or `stats`, or an empty raw form in a Modbus record | 15 | |
| A key that breaks the key pattern and is out of order, in a 1.999 record | 12 | 6 |
| A `point_id` that is a number | 16 | 19 |
| A bare upper-case ULID as `point_id`, with no `pt_` | 19 | |
| A `withheld` reading with a `value` of the wrong type | 16 | 25 |
| `{"status":"withheld","zz":1}` in a 1.0 record | 17 | |
| A text over the 8192-byte string limit | 11 | 22 |
| Raw-form bytes over their bound that would also decode | 22 | 23 |
| A BACnet raw form with no `charset`, over its bound | 22 | 23 |
| A raw form with bad hex, over its bound | 22 | 23 |
| A raw form whose `hex` is 1025 two-byte characters | 22 | 23 |
| A first sample before the window starts, with no `last` | 26 | 28 |
| `{"charset":0,"hex":"ZZ","zz":1}` in a 1.0 record | 17 | 23 |
| A histogram when no sample is numeric | 29 | |
| A histogram entry with a `count` of 0 | 29 | |
| A bad `point_id` and a bad `first_seen` | 19 | 20 |
| A coil with a `byte_order`, and a Modbus `reject` reading | 27 | 25 |
| A malformed `window_end` and a `count` of −1 | 20 | 21 |
| `{"status":"offered","zz":1}` in a 1.0 record | 17 | 25 |

1. `too_large`: the record is longer than 245760 bytes.
2. `invalid_utf8`: the bytes are not valid UTF-8, or begin with a byte order mark.
3. `syntax`: the bytes are not exactly one JSON object under RFC 8259 (for example, unterminated text, trailing data after the object, `NaN`, a number such as `01` or `1.`, an escape such as `\x`). A character from U+0000 to U+001F written raw inside a string is rule 10, not this rule.
4. `whitespace`: there is whitespace outside a string.
5. `duplicate_key`: an object has two members with the same key.
6. `key_order`: two members of an object with different keys are not in ascending order.
7. `escape`: a string uses a JSON escape other than the five of section 10.2.
8. `number_form`: a number is finite but not written in the form of section 10.3.
9. `non_finite`: a number's text rounds to infinity.
10. `forbidden_character`: a string holds a forbidden character (section 6.3), including a noncharacter, or holds any character from U+0000 to U+001F written raw rather than escaped.
11. `limits`: nesting, member, item or string length limits of section 10.1 are exceeded.
12. `key_name`: a key does not match `[a-z][a-z0-9_]{0,63}`.
13. `format`: `format` is missing, not a string, or not in the form of section 2.
14. `unsupported_version`: the major version is not one the reader implements.
15. `missing_field`: a field this document requires is missing: one marked required in a table, `status` of a reading (whatever the status, `withheld` included), `hex` of a raw form, a member of `flagged`, or `count` or `state` of a histogram entry. A field required only under a condition is covered by the rule for that condition instead: 23 for a raw form's `charset`, 25 for members of a reading, 28 for statistics, 29 for the histogram. A missing `format` is rule 13.
16. `wrong_type`: a field holds the wrong JSON type, such as a string where a number is required, or a Text that is neither a string nor a raw-form object.
17. `unknown_field`: a field this version does not define, in a record whose minor version is not greater than the reader's own.
18. `unknown_value`: a value not in a closed set; or a value not in an open set, in a record whose minor version is not greater than the reader's own. This includes an unknown source `kind`.
19. `point_id`: `point_id` is not `pt_` followed by 26 characters of lower-case Crockford base 32, the first `0` to `7` (section 3).
20. `timestamp`: a timestamp is not in the form of section 6.2, or names a date or time that does not exist.
21. `out_of_range`: an integer field holds a number that is not whole, or is outside the field's range.
22. `text_too_long`: a text is over its bound.
23. `raw_text`: a raw-form text has bad hex (its `hex` is not an even number of characters from `0-9a-f`); is used where the string form could carry the text; or has a `charset` where it must not, or lacks one where it must (section 6.3).
24. `identifier`: a hex or identifier field of a source (`mac`, `endpoint`, and the `sha256`, `id` and `point` of a `map`) has the wrong characters or length. A raw form's `hex` is rule 23, not this rule.
25. `reading_shape`: a reading's members do not match its `status` or `reason` (a `withheld` reading has no member this version defines except `status`), or its `basis` or `reason` does not fit the source kind, as section 6.4 sets out, including a failure recorded for `unknown-property` in a BACnet record; or a reading appears for a source kind it does not fit (`priority_array` in a Modbus record).
26. `time_order`: two times of one sampling window are out of the order section 9 requires: `window_start` ≤ `first` ≤ `last` ≤ `window_end`, and `window_start` ≤ `window_end`. No other pair of times is compared: `first_seen` and `last_seen` are compared with nothing (section 6.2).
27. `modbus_layout`: a Modbus source breaks the layout rules of section 7.2.
28. `stats`: a statistic is out of its stated range, breaks one of the relations of section 9 (including `min` or `max` that is not a state number on a discrete point), or is present or missing against its condition, including statistics for a Modbus value of more than one register whose map declares no word order (not checked for a `data_type` of a later minor version), and `flagged` in a Modbus record.
29. `histogram`: a histogram is present or missing against section 9, or breaks its rules there. For a Modbus point, whether a histogram is required or forbidden is not checked for a `data_type` of a later minor version; one that is present is still checked.
30. `empty_object`: `properties` or a `device` block has no members. Absent is the only way to say there is nothing.

## 13. Security notes

Records are built from what devices say, and a device can say anything. Treat every record as hostile input.

- **Bounded everything.** Every string, list, object and the record as a whole has a limit (sections 6.3 and 10.1). A reader checks the record length (rule 1) before parsing, and checks the other limits while parsing, before it allocates for a value. Rule 1 bounds one record, not how many a reader is sent: parsing time grows with the total, and number text is the costly part, since a reader reads each number correctly rounded and checks that its text is canonical. So a reader that accepts records from the network also limits the total bytes or records it will parse from one sender in a period of time. In one measurement, the `obm-evidence` crate, built for release, took about 0.7 s of CPU time per megabyte to read and write back a record made almost entirely of 17-digit numbers, so a record at the limit of 245760 bytes costs on the order of a fifth of a second; other parsers and machines will differ.
- **Text is never interpreted.** A name is not markup, a query, a template, a path, a command or a format string. A reader stores and displays it as data: escaped for whatever it is shown in, compared as bytes, never evaluated. Text that looks like markup or a shell command is valid and is kept as it was offered; the vectors include such text.
- **Control characters.** The forbidden characters have no use in names and descriptions and can drive terminals and logs, so they never appear in the string form. Text that holds them is carried in raw form, as hex, where it cannot act. A display layer must still neutralise characters that are allowed but can mislead, such as bidirectional overrides (U+202A to U+202E, U+2066 to U+2069).
- **No silent change.** A writer never truncates, normalises (no Unicode normalisation, no case folding, no trimming) or repairs text. A reader never does so before storing or forwarding. Comparison for matching is the mapper's business and happens on its own copy. Times are treated the same way: a reader never corrects a timestamp in what it stores or forwards, however wrong the writer's clock looks (section 6.2).
- **Strict syntax.** Duplicate keys, alternative escapes and alternative number forms are rejected, not resolved, so two readers can never see two different records in the same bytes.
- **Withheld means withheld.** A withheld reading carries no value. A writer must not let the value out through anything else: not through another member of the reading, such as a length, a digest or a hash of the value (rule 25 forbids them); not through the choice of status, so a value over its bound or of an unexpected type is still `withheld`, never `failed` with `too_long` and a `length`; and not through a field of a later minor version. Where even the existence of a property may not be said, the key is left out: an absent key then means either that the writer did not ask or that it may not say, and a reader cannot tell them apart.
- **No authority in the record.** The record names no site or organisation and carries no credentials. Who sent it is established by the transport.

## 14. Expected later additions

These are not part of format 1.0. Each is listed with what it needs, to show where the format has room. Reviewers need none of them in 1.0; a single bit within a register is expected to be the first:

- **A single bit within a Modbus register:** a new `data_type` value (the set is open), with a new optional member for the bit number.
- **String and 8-bit Modbus register types:** new `data_type` values.
- **Read Device Identification objects 3 (VendorUrl) and 6 (UserApplicationName):** new optional readings in the Modbus `device` block.
- **Whether a register map declares a point writable:** a new optional reading in `properties`, allowed only in a Modbus record.
- **Modbus serial devices read with no gateway:** a new source kind, because `endpoint` is required and is a TCP endpoint; a serial line has a port and line settings instead.
- **BACnet `Subordinate_List` of structured view objects, and BACnet `Tags`:** new optional readings in `properties`.

## 15. Decisions

Each entry says what was decided and why. The draft of this format put 22 questions to reviewers. An entry that settles one names it ("former question 3") and keeps the alternatives that were considered, one line each. Reviewers chose the draft's recommendation for every question except question 1. An entry decided after the review gives its date instead.

- **Point ids: `pt_` and a lower-case ULID** (former question 1). A point id is `pt_` followed by a ULID in lower-case Crockford base 32 (section 3). The other ids used alongside these records already have a type prefix and a lower-case ULID, and one id style should hold across them. Exactly one form is accepted, so a point id has one spelling and comparing bytes is enough.
  - Considered: the bare ULID in upper case, 26 characters, the ULID standard's own text form.
  - Considered: both forms accepted, which would give one point two spellings and two digests.
- **Canonical JSON with sorted keys** (former question 11). JSON is readable in a review and has a parser in every language; the canonical rules make it exact. Keys are sorted rather than kept in a schema order so that a field added by a later minor version has a defined place, and an older reader can check and preserve it without knowing it.
  - Considered: fields in a fixed schema order with no floating-point text, real values carried as their binary64 bit patterns in hex. It is exact too, but vectors and records cannot be read in a review, and a field of a later minor version has no defined place.
- **One accepted form** (former question 8). Readers reject non-canonical bytes instead of normalising them, so the same record cannot be sent two ways and its digest is a property of the record.
  - Considered: a second, lenient reading mode that accepts any JSON and writes it back in canonical form, which would make what is accepted depend on the reader.
- **Shortest round-trip numbers in the ECMAScript layout.** Well defined, widely implemented (RFC 8785 relies on it), and exact for every binary64 value. Counts and ratios are integers: shares are given as counts, so the only real-valued fields are values the source offered and three statistics.
- **A BACnet REAL is widened exactly to binary64** (former question 6). One number type, and exact: `21.3` read as a REAL is written `21.299999237060547`. A reader that wants the shorter text can show a REAL as its shortest binary32 text, working the width out from the object type and the property: for a standard object type (0 to 127) the data type of each property, and of the present value, is fixed, except where the standard allows a choice of types, such as the Channel object (53), whose values are shown as binary64. That holds only for values the source offered (properties, and the `min` and `max` of samples) of standard object types. `mean`, a binary64 the writer computed, and every value of a vendor object type (128 and up), whose data types this format does not know, are shown as binary64. So the record needs no width field.
  - Considered: the shortest decimal that reads back as the same binary32, which needs the field's original width in the record.
- **Readings with a status.** "Not asked", "not offered", "offered" (an empty value included), "failed" and "withheld" are five different facts, and a mapper weighs them differently, so each has its own encoding. `withheld` is a status of its own because it says what no other case says: the property exists and the writer read it. A failure reason would say the read failed, and an absent key says nothing about the property: it is how a writer says "not asked", and also how it leaves out a property whose existence its policy does not let it state.
- **Raw form for text that cannot be shown safely** (former question 4). Rejecting such text would lose evidence and stripping it would change it; hex keeps it exact and inert.
  - Considered: rejecting the reading as `undecodable`, which loses the evidence.
  - Considered: allowing the characters, escaped with `\u`, which lets them reach terminals and logs and gives the same text two encodings.
- **Text bounds of 1024, 4096 and 256 bytes, and 256 state texts** (former question 5). 1024 bytes for names, 4096 for descriptions and locations, 256 for other text, and at most 256 state texts. Well above what devices use, and small enough to bound memory.
  - Considered: one bound of 4096 for all text.
- **Bounds are measured in the form written** (former question 20). The string form is chosen whenever it can carry the text, and the bound then applies to what is in the record, so a reader checks a bound without decoding anything.
  - Considered: the bytes offered, whatever the form, which needs decoding to check.
- **Unknown fields gated by minor version** (former question 2). Preserving fields from a newer minor version keeps relays lossless; rejecting unknown fields in a record that claims a version the reader knows catches mistakes such as misspelled names. A store that keeps the bytes it receives unchanged relays a record of any later minor version; the first receiving platform's store does this.
  - Considered: always preserved, which lets misspellings through.
  - Considered: always an error, which makes every addition a new major version.
- **Extension kinds `x-…`** (former question 3). Allowed, opaque and preserved, so a new source can be tried before it is specified. A store that keeps received bytes unchanged relays them like any other record.
  - Considered: not allowed, so every new source waits for a minor version.
- **Version as `obm-evidence/MAJOR.MINOR` in the record.** Each record stands alone in storage and in queues, so each carries its version.
- **No site or organisation in the record.** They come from the sender, so a record cannot claim to belong to someone else's site.
- **Digest tagged `obm:evidence1:`.** The tag names what was hashed and the format's major version, so a digest cannot be mistaken for the digest of another format or another major version. The site model snapshot, a later format of this project, will use the same canonical JSON rules as this format, with its own tag, `obm:model1:`.
- **A digest over a group of records belongs to the transport** (former question 9). This format defines the digest of one record. A digest over a group, such as all the records of one device or of one scan, is defined by the transport that sends or confirms records in groups, over the records' digests. That keeps this format independent of how records travel.
  - Considered: defining the group digest here.
- **Statistics over one window, as counts** (former question 10). Two writers that see the same samples write the same counts, `min` and `max`. The histogram counts samples per state, which is exact and independent of sampling gaps.
  - Considered: the share of time per state, which needs the sample times and depends on gaps between samples.
- **`mean` is the writer's own result** (former question 12). It is the writer's computed mean, clamped into `min` to `max`: useful, and honest about what it is. It is not reproducible, so a reader checks only that it lies in `min` to `max`. The first receiving platform compares it only against a range, never for equality, and keys nothing on it; it stores and addresses records by the digest of the bytes received, so two writers that differ in its last bits cause no conflict.
  - Considered: dropping `mean`.
  - Considered: defining it as the binary64 nearest the exact mean, which every writer could compute but only with exact arithmetic.
  - Considered: carrying an exact sum instead, from which a reader computes the mean.
- **Modbus statistics over the raw decoded value** (former question 7). That is what the source offered, and it is exact. Applying `scale` and `offset` is arithmetic a reader can do with values already in the record, and section 7.2 fixes that arithmetic so two readers agree.
  - Considered: statistics over the value after `scale` and `offset`, which is not exact and not what the source offered.
- **A Modbus point's declared numbers stay in the map's units.** `min_present_value`, `max_present_value`, `cov_increment` and `relinquish_default` are the map's numbers unchanged, and `scale` and `offset` are not applied to them. The record carries declarations unchanged and derives nothing. A reader that compares the limits with the statistics scales the statistics first, and scales a difference by the absolute value of `scale` alone (section 9).
- **Observations, not derivations** (former questions 14 and 16). The record says whether an object offered a `Priority_Array` and how many entries it reported, by the procedure of section 8, not whether the object is "commandable". It leaves word and byte order absent when the map declares none instead of filling in a default. And `properties` or a `device` block that would be empty is left out. Each fact has one encoding.
  - Considered, for orders: the Modbus default (high byte first) filled in for byte order.
  - Considered, for the priority array: a boolean "has a priority array".
  - Considered, for the priority array: the entries themselves, which are present values and not evidence for mapping.
- **`flagged` is BACnet only.** Status flags are a BACnet property; a Modbus point has none, so a Modbus record that counts them is wrong, in the same way as one with a `priority_array`. Records of extension kinds and later kinds keep `flagged`, whose meaning is defined here.
- **Raw-form `charset` follows the source kind** (former question 18). BACnet text always has a character set, so a BACnet raw form names it; Modbus text has none, so a Modbus raw form never does. One fact, one encoding.
  - Considered: `charset` always optional, which gives the same text two encodings.
- **Discrete points and their histograms** (former questions 13 and 17). The histogram is required for discrete points with a numeric sample and at most 256 distinct values, never present for analog objects, and optional for every other type; a validator can check all three. Discrete points are the object types whose present value is a state: binary, multistate, life safety, load control, access door and binary lighting output, that is 3, 4, 5, 13, 14, 19, 21, 22, 28, 30 and 55. Because the list of required types cannot grow in a minor version, types not on it are optional rather than forbidden, including types whose values are not states, such as 23, 24, 46 and 54.
  - For Modbus, the rules cover only the data types this version defines, because a reader of this version cannot know what a later data type means: whether its values are states, numbers or neither. So coils and discrete inputs of type `bool` need a histogram, and the state-number rule applies to their `min` and `max`. Registers of the defined types never have a histogram. A coil, discrete input or register of a later minor version's data type, such as a single bit within a register, may have a histogram and need not, and the state-number rule does not apply to it.
  - Considered: a histogram at the writer's choice for any point whose samples are whole numbers, which a validator cannot check.
  - Considered: requiring it only for binary and multistate objects (3, 4, 5, 13, 14, 19).
- **On a discrete point, a value that is not a state number is non-numeric** (former question 21). A binary value read as 0.5 or a multistate value of −1 is still recorded, as an observation of something that is not a state, and the histogram stays checkable. A discrete point is one of the BACnet object types listed in section 9, or a Modbus coil or discrete input of type `bool`. On any other point, a value that is not a state number is an ordinary numeric sample.
  - Considered: dropping the histogram for that window.
  - Considered: rejecting the record.
- **Modbus statistics need a declared word order, not a declared byte order** (former question 22). The Modbus protocol fixes the order of the two bytes in a register, high byte first, so a register whose map declares no byte order is decoded in that order. Most register maps declare none, and requiring one would leave them without statistics. The protocol fixes no order of registers within a value, so a value of more than one register whose map declares no word order has no statistics, rather than statistics decoded under a guessed order. Either way, the record leaves an undeclared order absent. The rule covers only the data types this version defines, because a reader of this version cannot know how a later data type is decoded: a text type over several registers, for example, may need no word order. So a record of a later minor version with a new data type and statistics still reads.
  - Considered: no statistics unless every order the value needs is declared, which leaves most register maps without statistics.
- **How a rejection is reported** (former question 15). Accept or reject is the contract. The rule number is informative, with an order of checks so that implementations usually agree. The first receiving platform logs the rule number as a hint and does not act on it.
  - Considered: the rule number as part of conformance, which needs a complete order of checks for every field.
- **A BBMD-forwarded answer names the originating device** (former question 19). For an answer from the local network, the address in the Forwarded-NPDU identifies the device whichever BBMD forwarded it; a routed answer keeps its network-layer source.
  - Considered: the BBMD's address, with the original in a separate field.
- **A later minor version is relayed, not edited.** An older reader cannot know what its preserved fields mean, so it may only pass the bytes on.
- **A record is at most 245760 bytes** (decided 29 Nov 2026, before the freeze). The limit was 1048576 bytes. It is now 240 KiB, so that every valid record fits in one message of a transport whose messages carry at most 255 KiB, with 15 KiB left for the transport's own wrapper. A record is never split, and a sender and a receiver have one path for every record. The largest record of format 1.0 with a `bacnet` or `modbus` source is 184844 bytes (section 10.1), so the lower limit rejects no such record. What it takes away is room for extension kinds and for the fields of later minor versions, which share the same limit, since a limit never changes within a major version.
  - Considered: keeping 1048576 bytes, with a second way to deliver a record too large for one message. Every sender and receiver would build and test two paths, the second for records the defined fields cannot produce.
  - Considered: keeping 1048576 bytes and requiring every transport to carry messages that large. Every transport would then carry messages more than five times larger than any record the defined fields can produce.
- **Only the times of one sampling window are ordered** (decided 29 Nov 2026, before the freeze). Until then `last_seen` could not be before `first_seen`, no sample could be before `first_seen`, and the last sample could not be after `last_seen`. `first_seen` is fixed when the point id is minted, and a record is never repaired, so a writer whose clock ran ahead at that moment, before its time was set, could write no valid record for the point until real time passed the minted time. Now `first_seen` is compared with nothing, and a wrong clock is not an error (section 6.2). `last_seen` is compared with nothing either: it is the latest answer among all the observations in the record, not a time of the window, so a clock that steps back between the last sample and a later property read puts it before `last` in an honest record. The order inside one sampling window stays, because a writer can make it hold whatever its wall clock does, by timing the window from a monotonic clock (section 9).
  - Considered: keeping the comparisons and minting point ids only once the writer's clock is synchronised. A writer with no time source could then discover nothing, and a clock that steps back after it was synchronised breaks the comparisons all the same.
  - Considered: keeping the comparisons and letting a registry move `first_seen`. It would then change from scan to scan and no longer say when the point was first seen.
  - Considered, for `last` ≤ `last_seen`: keeping it and having a writer take every time in a record from one monotonic reading. That holds only while the window and the last answer fall in one run of the writer; after a restart the writer would have to drop the statistics.
  - Considered, for `last` ≤ `last_seen`: keeping it and having a writer raise `last_seen` to at least `last`. `last_seen` would then no longer be what the clock read.

## 16. Resolved questions

The draft of this format put 22 numbered questions to reviewers. All are settled. Each answer is an entry in section 15 that names its former number and keeps the alternatives that were considered.

## 17. Test vectors

[`vectors/manifest.json`](vectors/manifest.json) lists every vector: its file, whether it is valid, for a valid one its digest, for an invalid one the number and name of the rule a reader reports under the order of checks in section 12, any other rules it breaks (`also_breaks`), and a line on what it tests. Valid vectors are exactly their canonical bytes, with no line feed at the end; an implementation passes when it reads each valid vector and writes back the same bytes, and rejects each invalid one. Vectors of a later minor version use minor version 999. [`vectors/powers-of-two.json`](vectors/powers-of-two.json) gives the canonical text of every positive power of two.

The vectors are written by [`generator/gen.py`](generator/gen.py), which takes the vectors from `cases_base.py`, `cases_later.py` and `cases_limits.py` beside it: a second implementation of the encoding in Python that shares no code with the Rust crate and needs only the standard library. [`generator/check_rfc8785.py`](generator/check_rfc8785.py) checks the valid vectors against RFC 8785 (section 10.5). To regenerate the vectors and compare, from the repository root: `python3 -B spec/evidence/generator/gen.py spec/evidence/vectors`, then `git diff --exit-code spec/evidence/vectors`, then the crate's tests, which read every file it writes. All names, addresses and identifiers in the vectors are invented.

Three vectors are about the size limit of section 10.1. `valid/size-limit-exact.json` is exactly 245760 bytes and must be read; `invalid/01-size-limit-plus-one.json` is the same record with one more byte of padding, breaks no rule but rule 1, and must be rejected. Both are 1.0 records whose padding is the members of an extension source. `valid/largest-defined-record.json`, 184844 bytes, is the largest record of format 1.0 with a source kind this version defines.
