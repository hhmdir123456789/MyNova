# 来源与授权（NOTICE）

## 上游字体

| 文件 | 用途 | 大小 | SHA-256（前 16 位） |
|---|---|---|---|
| `C:\Windows\Fonts\NotoSansSC-VF.ttf` | 16/24/32 格取形（wght 438 / 438 / 438） | 17,773,244 B | `763146584cf07102` |

- 字体：Noto Sans SC（可变字体；16 与 24 格 Weight 600，32 格 Weight 650）
- 版权：Copyright 2014-2020 Adobe (http://www.adobe.com/)，含保留字体名 `Source`
- 许可：SIL Open Font License 1.1（全文见 `OFL.txt`）

## 派生方式

1. 在 16 / 24 / 32 px 下用 FreeType 单色栅格（`mode="1"`，按格数设 Weight）取形，得到 16×16 / 24×24 / 32×32 点阵；
2. 按 1 格 = 1 单元写回 TrueType 轮廓（每个字由若干矩形拼成）；
3. 在横/竖端点追加 1–3 格宋体起收笔（自动规则 `auto_serif.py`）；
4. 重新命名、重设度量并打包为 TTF。

派生字体名已改为 `DM HeiSong Pixel*`，未使用保留字体名 `Source`，也未使用 `Noto` 作为字体名。

## 派生字体

| 文件 | 字体名 | 字符数 | SHA-256（前 16 位） |
|---|---|---|---|
| `DMHeiSongPixel-Regular.ttf` | DM HeiSong Pixel | 6763 + 拉丁 | `a939fff52262e3a0` |
| `DMHeiSongPixelSmall-Regular.ttf` | DM HeiSong Pixel Small | 6763 + 拉丁 | `37d146180eb51fc8` |
| `DMHeiSongPixelDisplay-Regular.ttf` | DM HeiSong Pixel Display | 195 + 拉丁 | `a61d131345b5af40` |
| `DMHeiSongPixel12-Regular.ttf` | DM HeiSong Pixel 12 | 6763 + 拉丁 | `c107743b17699d79` |
| `DMHeiSongPixel20-Regular.ttf` | DM HeiSong Pixel 20 | 6763 + 拉丁 | `47da004b884fa678` |

上述字体按 OFL 1.1 发布：可免费使用、修改、随软件分发或销售，但**不得单独售卖字体本身**；分发时须随附
`OFL.txt` 与本 NOTICE；修改版不得使用保留字体名 `Source`。

## 版本

三套字体统一为 **Version 1.000**（初次发布编号）。

## 点阵骨架

`skeletons/grid24.json`、`grid16.json`、`grid32.json` 是从上述点阵导出的可编辑骨架，同样属于 OFL 的 Modified Version，分发时同样适用本说明的授权与署名要求。

## 不含中易字库

本项目早期版本曾以 SimHei（中易黑体）取形，仅作提案演示，相关产物已移到 `proposal/`，
**不得分发**。当前 `font_daming/` 与 `dm-wb-plugin/assets/` 中的字体均来自 Noto Sans SC。
