# ip4limit documentation

Choose your language:

| Language | Guide | PDF |
| --- | --- | --- |
| English | [How to use](HOW_TO_USE_EN.md) | [PDF](pdfs/how-to-use-en.pdf) |
| 한국어 | [사용 가이드](HOW_TO_USE_KO.md) | [PDF](pdfs/how-to-use-ko.pdf) |
| 简体中文 | [使用指南](HOW_TO_USE_ZH_CN.md) | [PDF](pdfs/how-to-use-zh-cn.pdf) |
| Español | [Guía de uso](HOW_TO_USE_ES.md) | [PDF](pdfs/how-to-use-es.pdf) |
| 日本語 | [利用ガイド](HOW_TO_USE_JA.md) | [PDF](pdfs/how-to-use-ja.pdf) |

Shared deployment resource:

- [Kubernetes manifest](kubernetes.yaml)

## Regenerate the PDFs

Run from the repository root with Google Chrome or Chromium installed:

```bash
node scripts/render-doc-pdfs.mjs
```

Set `CHROME_BIN` when the browser executable has a different name or path.
