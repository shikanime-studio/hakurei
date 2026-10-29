"""Generate a multi-size .ico from the reimu.png sprite for winresource embedding."""
from PIL import Image
import io, struct

src = Image.open('hakurei-app/assets/sprites/reimu.png')
print(f'Source: {src.size} {src.mode}')

sizes = [16, 32, 48, 64, 256]
entries = []
data = b''
offset = 6 + 16 * len(sizes)
for s in sizes:
    resized = src.convert('RGBA').resize((s, s), Image.LANCZOS)
    buf = io.BytesIO()
    resized.save(buf, format='PNG')
    png = buf.getvalue()
    entries.append(struct.pack('<BBBBHHII', s & 0xFF, s & 0xFF, 0, 1, 0, 0, len(png), offset))
    data += png
    offset += len(png)

ico = struct.pack('<HHH', 0, 1, len(sizes)) + b''.join(entries) + data
out = 'hakurei-app/assets/hakurei.ico'
open(out, 'wb').write(ico)
print(f'Generated {out}: {len(ico)} bytes ({len(sizes)} sizes: {sizes})')
