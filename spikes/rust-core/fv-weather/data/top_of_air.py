#!/usr/bin/env python3
"""What the sun would give the station's ground with no air above it, for each day
of the year, as top_of_air.bin, which `light::global_kj` reads: 365 rows of three
little-endian u16s.
Usage: python3 -I top_of_air.py top_of_air.bin

  1  a day's sunlight on the flat at the top of the air, kJ/m2: FAO-56 (Allen et
     al. 1998) equations 21 and 23 to 25, but with the solar constant 1353 W/m2, on
     which Cowley (1978) based his fractions
  2  hours from sunrise to sunset, 0.01 h, with the air bending the light by 34
     minutes of arc: Cowley's day length allows for "average atmospheric refraction"
  3  his b, in 1/10,000: 0.462 in December and 0.534 in June, read at Lyneham (grid
     reference SU 01 78) from his Figures 3(c) and (d); between them a cosine, as he
     gives no other month"""
import math, struct, sys
LAT = math.radians(51.503)
out = bytearray()
for J in range(1, 366):
    year = 2 * math.pi * J / 365
    dr, dec = 1 + 0.033 * math.cos(year), 0.409 * math.sin(year - 1.39)
    flat, tilt = math.sin(LAT) * math.sin(dec), math.cos(LAT) * math.cos(dec)
    ws = math.acos(-flat / tilt)
    top = 1353 * 86400 / math.pi * dr * (ws * flat + tilt * math.sin(ws)) / 1000
    seen = math.acos((math.sin(math.radians(-34 / 60)) - flat) / tilt)
    b = 0.462 + (0.534 - 0.462) * (0.5 - 0.5 * math.cos(2 * math.pi * (J + 10) / 365))
    out += struct.pack("<3H", round(top), round(2400 / math.pi * seen), round(b * 10000))
open(sys.argv[1], "wb").write(out)
