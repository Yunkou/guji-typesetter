"""第三版朱印 Logo：把圆角外面的四个白角抠成透明，图形本身不动。"""
from PIL import Image, ImageDraw, ImageFilter
from collections import deque

SRC = 'logo-v3-zhuyin-source.jpg'
im = Image.open(SRC).convert('RGB')
W, H = im.size
px = im.load()
lum = lambda p: sum(p) / 3.0

INK = 13.0      # 墨底
WHITE = 255.0

# 1) 从四个角泛洪：只走过比墨底亮的像素（白角 + 抗锯齿过渡带），墨底挡住，碰不到印心的白符号
outside = bytearray(W * H)
q = deque()
for c in [(0, 0), (W - 1, 0), (0, H - 1), (W - 1, H - 1)]:
    outside[c[1] * W + c[0]] = 1
    q.append(c)
while q:
    x, y = q.popleft()
    for nx, ny in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
        if 0 <= nx < W and 0 <= ny < H and not outside[ny * W + nx] and lum(px[nx, ny]) > 60:
            outside[ny * W + nx] = 1
            q.append((nx, ny))

# 2) 过渡带往里扩 2 像素，接住 JPEG 造成的深色镶边
mask = Image.frombytes('L', (W, H), bytes(255 if v else 0 for v in outside))
band = mask.filter(ImageFilter.MaxFilter(5))
bp = band.load()

out = Image.new('RGBA', (W, H))
op = out.load()
stats = {'transparent': 0, 'partial': 0}
for y in range(H):
    for x in range(W):
        r, g, b = px[x, y]
        if not bp[x, y]:
            op[x, y] = (r, g, b, 255)
            continue
        L = (r + g + b) / 3.0
        a = (WHITE - L) / (WHITE - INK)
        a = 0.0 if a < 0.04 else min(a, 1.0)   # JPEG 噪声：接近白的当全透明
        if a <= 0.0:
            op[x, y] = (0, 0, 0, 0)
            stats['transparent'] += 1
            continue
        # 去掉白底的贡献，还原墨色：obs = a*C + (1-a)*255
        col = tuple(max(0, min(255, round((v - (1 - a) * WHITE) / a))) for v in (r, g, b))
        op[x, y] = (*col, round(a * 255))
        if a < 1.0:
            stats['partial'] += 1
out.save('icon-macos-1024.png', optimize=True)
print(stats, 'outside px', sum(outside))
