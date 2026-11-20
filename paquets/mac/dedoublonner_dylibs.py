#!/usr/bin/env python3
"""Retire les LC_LOAD_DYLIB en double d'un exécutable Mach-O 64 bits.

L'éditeur de liens de zig (compilation croisée depuis Linux) répète une
bibliothèque système chaque fois qu'un crate la demande ; l'éditeur de liens
d'Apple les fusionne. On fait pareil après coup, avant de signer.

Attention : chaque symbole importé désigne sa bibliothèque par son NUMÉRO
d'ordre parmi les LC_LOAD_DYLIB. Retirer une commande décale les numéros ;
il faut donc réécrire les références (opcodes de liaison de LC_DYLD_INFO et
champ n_desc de la table des symboles). Les numéros ne font que baisser :
chaque opcode garde sa taille (un ULEB est réécrit sur autant d'octets).

Usage : dedoublonner_dylibs.py binaire   (modifie le fichier en place ;
un binaire universel doit être traité architecture par architecture ;
la signature existante devient fausse : re-signer ensuite)
"""
import struct
import sys

MH_MAGIC_64 = 0xFEEDFACF
LC_LOAD_DYLIB = 0xC
LC_LOAD_WEAK_DYLIB = 0x80000018
LC_REEXPORT_DYLIB = 0x8000001F
LC_LAZY_LOAD_DYLIB = 0x20
LC_LOAD_UPWARD_DYLIB = 0x80000023
DYLIB_CMDS = {LC_LOAD_DYLIB, LC_LOAD_WEAK_DYLIB, LC_REEXPORT_DYLIB, LC_LAZY_LOAD_DYLIB, LC_LOAD_UPWARD_DYLIB}
LC_DYLD_INFO = 0x22
LC_DYLD_INFO_ONLY = 0x80000022
LC_SYMTAB = 0x2
LC_DYLD_CHAINED_FIXUPS = 0x80000034


def uleb(data, i):
    v, shift = 0, 0
    while True:
        b = data[i]
        v |= (b & 0x7F) << shift
        shift += 7
        i += 1
        if b < 0x80:
            return v, i


def write_uleb_fixed(data, start, end, value):
    """Écrit `value` en ULEB sur exactement end - start octets."""
    n = end - start
    for k in range(n):
        b = value & 0x7F
        value >>= 7
        data[start + k] = b | (0x80 if k < n - 1 else 0)
    assert value == 0, "valeur trop grande pour la place disponible"


def skip_cstring(data, i):
    while data[i] != 0:
        i += 1
    return i + 1


def remap_bind(data, off, size, remap, label):
    """Réécrit les numéros de bibliothèque d'un flux d'opcodes de liaison."""
    i, end, changed = off, off + size, 0
    while i < end:
        b = data[i]
        op, imm = b & 0xF0, b & 0x0F
        i += 1
        if op == 0x00:  # DONE (le flux paresseux en contient plusieurs)
            continue
        elif op == 0x10:  # SET_DYLIB_ORDINAL_IMM
            new = remap[imm]
            if new != imm:
                assert new < 16
                data[i - 1] = 0x10 | new
                changed += 1
        elif op == 0x20:  # SET_DYLIB_ORDINAL_ULEB
            v, j = uleb(data, i)
            new = remap[v]
            if new != v:
                write_uleb_fixed(data, i, j, new)
                changed += 1
            i = j
        elif op == 0x30:  # SET_DYLIB_SPECIAL_IMM
            pass
        elif op == 0x40:  # SET_SYMBOL_TRAILING_FLAGS_IMM
            i = skip_cstring(data, i)
        elif op == 0x50:  # SET_TYPE_IMM
            pass
        elif op in (0x60, 0x70, 0x80, 0xA0):  # SLEB / ULEB à un opérande
            _, i = uleb(data, i)  # un SLEB se saute comme un ULEB
        elif op in (0x90, 0xB0):
            pass
        elif op == 0xC0:  # ULEB_TIMES_SKIPPING_ULEB
            _, i = uleb(data, i)
            _, i = uleb(data, i)
        elif op == 0xD0:  # THREADED
            if imm == 0x00:
                _, i = uleb(data, i)
        else:
            sys.exit(f"{label} : opcode de liaison inconnu 0x{b:02x}")
    return changed


def main(path):
    data = bytearray(open(path, "rb").read())
    magic, _cpu, _sub, _ftype, ncmds, sizeofcmds, _flags, _res = struct.unpack_from("<IiiIIIII", data, 0)
    if magic != MH_MAGIC_64:
        sys.exit(f"{path} : pas un Mach-O 64 bits petit-boutiste")
    off = 32
    kept, seen = [], {}
    remap = {0: 0}  # 0 = soi-même ; les valeurs spéciales (négatives) ne passent pas par ici
    old_ord = 0
    dyld_info = symtab = None
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", data, off)
        raw = bytes(data[off : off + size])
        if cmd == LC_DYLD_CHAINED_FIXUPS:
            sys.exit(f"{path} : correctifs chaînés non pris en charge, rien n'est modifié")
        if cmd in DYLIB_CMDS:
            old_ord += 1
            name_off = struct.unpack_from("<I", raw, 8)[0]
            name = raw[name_off:].split(b"\0", 1)[0]
            if name in seen:
                remap[old_ord] = seen[name]
                off += size
                continue
            seen[name] = len(seen) + 1
            remap[old_ord] = seen[name]
        if cmd in (LC_DYLD_INFO, LC_DYLD_INFO_ONLY):
            dyld_info = struct.unpack_from("<10I", raw, 8)
        if cmd == LC_SYMTAB:
            symtab = struct.unpack_from("<4I", raw, 8)
        kept.append(raw)
        off += size
    removed = old_ord - len(seen)
    if removed == 0:
        print(f"{path} : aucun doublon")
        return
    # Références des symboles importés.
    changed = 0
    if dyld_info:
        _ro, _rs, bind_off, bind_size, _wo, _ws, lazy_off, lazy_size, _eo, _es = dyld_info
        changed += remap_bind(data, bind_off, bind_size, remap, "liaison")
        # La liaison « weak » ne désigne pas de bibliothèque.
        changed += remap_bind(data, lazy_off, lazy_size, remap, "liaison paresseuse")
    if symtab:
        symoff, nsyms, _stroff, _strsize = symtab
        for k in range(nsyms):
            p = symoff + 16 * k
            n_type = data[p + 4]
            n_desc = struct.unpack_from("<H", data, p + 6)[0]
            ordinal = n_desc >> 8
            # Symboles non définis (N_UNDF, externes) avec un numéro de bibliothèque ordinaire.
            if (n_type & 0x0E) == 0 and (n_type & 0x01) and 0 < ordinal < 0xFE and ordinal in remap:
                new = remap[ordinal]
                if new != ordinal:
                    struct.pack_into("<H", data, p + 6, (n_desc & 0xFF) | (new << 8))
    blob = b"".join(kept)
    data[32 : 32 + sizeofcmds] = blob + b"\0" * (sizeofcmds - len(blob))
    struct.pack_into("<II", data, 16, len(kept), len(blob))
    open(path, "wb").write(data)
    print(f"{path} : {removed} doublon(s) retiré(s), {changed} référence(s) renumérotée(s)")


if __name__ == "__main__":
    main(sys.argv[1])
