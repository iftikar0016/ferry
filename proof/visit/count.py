"""count.py: a program of a few bytes that writes what the processor it runs on has counted (rdtsc), as base64. No clock of the
kernel's says that alone: each of them is put right from something else when a machine goes on."""
import base64, struct
# rdtsc; shl rdx,32; or rax,rdx; push rax; write(1, rsp, 8); exit(0)
code = bytes.fromhex('0f31' '48c1e220' '4809d0' '50' 'bf01000000' '4889e6' 'ba08000000' 'b801000000' '0f05' '31ff' 'b83c000000' '0f05')
at, head = 0x400000, 64 + 56
elf = b'\x7fELF\2\1\1' + bytes(9) + struct.pack('<HHIQQQIHHHHHH', 2, 62, 1, at + head, 64, 0, 0, 64, 56, 1, 0, 0, 0)
print(base64.b64encode(elf + struct.pack('<IIQQQQQQ', 1, 5, 0, at, at, head + len(code), head + len(code), 4096) + code).decode())
