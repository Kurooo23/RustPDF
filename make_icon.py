import os
from PIL import Image, ImageDraw, ImageFont

size = 512
img = Image.new('RGBA', (size, size), (0, 0, 0, 0))
draw = ImageDraw.Draw(img)

pad = 28
r = 110

# Draw red squircle base
draw.rounded_rectangle([pad, pad, size - pad, size - pad], radius=r, fill=(225, 30, 38, 255))

# Subtle inner shadow / border
draw.rounded_rectangle([pad, pad, size - pad, size - pad], radius=r, outline=(180, 20, 25, 255), width=3)

# White Document sheet
doc_x0, doc_y0 = 125, 95
doc_x1, doc_y1 = 387, 415
doc_r = 16
fold = 75

# Main white page
points = [
    (doc_x0, doc_y0),
    (doc_x1 - fold, doc_y0),
    (doc_x1, doc_y0 + fold),
    (doc_x1, doc_y1),
    (doc_x0, doc_y1),
]
draw.polygon(points, fill=(255, 255, 255, 255))

# Folded triangle in top right
fold_points = [
    (doc_x1 - fold, doc_y0),
    (doc_x1, doc_y0 + fold),
    (doc_x1 - fold, doc_y0 + fold),
]
draw.polygon(fold_points, fill=(200, 200, 208, 255))
draw.line([(doc_x1 - fold, doc_y0), (doc_x1 - fold, doc_y0 + fold), (doc_x1, doc_y0 + fold)], fill=(160, 160, 170, 255), width=2)

# Red accent badge on document
pill_y0, pill_y1 = 225, 325
pill_x0, pill_x1 = 150, 362
draw.rounded_rectangle([pill_x0, pill_y0, pill_x1, pill_y1], radius=20, fill=(220, 28, 36, 255))

# 'PDF' text
try:
    font = ImageFont.truetype('arialbd.ttf', 58)
except:
    font = ImageFont.load_default()

draw.text((256, 275), 'PDF', fill=(255, 255, 255, 255), font=font, anchor='mm')

# Three subtle gray lines representing document text below badge
line_color = (210, 212, 218, 255)
draw.line([(160, 350), (350, 350)], fill=line_color, width=6)
draw.line([(160, 370), (320, 370)], fill=line_color, width=6)
draw.line([(160, 390), (280, 390)], fill=line_color, width=6)

# Save PNG and ICO
os.makedirs('E:/Projek/replica-pdf/assets', exist_ok=True)
img.save('E:/Projek/replica-pdf/assets/app_icon.png', 'PNG')

# Save multi-size ICO
icon_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
img.save('E:/Projek/replica-pdf/assets/app_icon.ico', format='ICO', sizes=icon_sizes)
print('Icon generated successfully!')
