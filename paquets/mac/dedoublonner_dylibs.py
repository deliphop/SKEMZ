#!/usr/bin/env python3
"""Retire les LC_LOAD_DYLIB en double d'un exécutable Mach-O 64 bits.

L'éditeur de liens de zig (compilation croisée depuis Linux) répète une
bibliothèque système chaque fois qu'un crate la demande ; l'éditeur de liens
d'Apple les fusionne. On fait pareil après coup, avant de signer.

Usage : dedoublonner_dylibs.py binaire   (modifie le fichier en place ;
un binaire universel doit être traité architecture par architecture ;
la signature existante devient fausse : re-signer ensuite)
"""
import struct
import sys

MH_MAGIC_64 = 0xFEEDFACF
LC_LOAD_DYLIB = 0xC
LC_LOAD_WEAK_DYLIB = 0x80000018


def main(path):
    data = bytearray(open(path, "rb").read())
    magic, _cpu, _sub, _ftype, ncmds, sizeofcmds, _flags, _res = struct.unpack_from("<IiiIIIII", data, 0)
    if magic != MH_MAGIC_64:
        sys.exit(f"{path} : pas un Mach-O 64 bits petit-boutiste")
    off = 32
    kept, seen, removed = [], set(), 0
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", data, off)
        raw = bytes(data[off : off + size])
        if cmd in (LC_LOAD_DYLIB, LC_LOAD_WEAK_DYLIB):
            name_off = struct.unpack_from("<I", raw, 8)[0]
            name = raw[name_off:].split(b"\0", 1)[0]
            if name in seen:
                removed += 1
                off += size
                continue
            seen.add(name)
        kept.append(raw)
        off += size
    blob = b"".join(kept)
    data[32 : 32 + sizeofcmds] = blob + b"\0" * (sizeofcmds - len(blob))
    struct.pack_into("<II", data, 16, len(kept), len(blob))
    open(path, "wb").write(data)
    print(f"{path} : {removed} commande(s) retirée(s), {len(kept)} restantes")


if __name__ == "__main__":
    main(sys.argv[1])
