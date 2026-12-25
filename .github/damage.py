"""Change one byte of the program inside an installer: damage.py <installer> <program> <result>"""
import sys

installer, program = (bytearray(open(p, "rb").read()) for p in sys.argv[1:3])
at = installer.find(program)
assert at > 0, "the program is not inside"
installer[at + len(program) // 2] ^= 1
open(sys.argv[3], "wb").write(installer)
