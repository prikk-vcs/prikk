#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""The independent computation behind `tests::a_fixed_chain_gives_a_fixed_trust_tip` (0.61.0 Series 2 part 1): the rules of `trust_chain.rs`'s module doc, written
again with `hashlib` and `struct`, and nothing from this repository. Run it and compare its output with the constants in `tests.rs`."""
import hashlib, struct

def sha(*parts): return hashlib.sha256(b"".join(parts)).digest()
def s16(text): b = text.encode(); return struct.pack(">H", len(b)) + b

epoch = sha(b"prikk.trust.root-epoch.v1\0", struct.pack(">I", 2), s16("maintainer"), bytes([0xA1]) * 32, s16("second"), bytes([0xA2]) * 32)

def body(seq, previous, action):
    return struct.pack(">Q", seq) + previous + action + b"\x00"

add = bytes([1]) + s16("third") + bytes([0xA3]) * 32
remove = bytes([2]) + s16("second")
first = body(1, epoch, add)
first_hash = sha(b"prikk.trust.transition.record.v1\0", first)
second = body(2, first_hash, remove)
second_hash = sha(b"prikk.trust.transition.record.v1\0", second)
print("KNOWN_EPOCH =", epoch.hex())
print("KNOWN_FIRST =", first_hash.hex())
print("KNOWN_SECOND =", second_hash.hex())
print("KNOWN_FIRST_BODY =", first.hex())
