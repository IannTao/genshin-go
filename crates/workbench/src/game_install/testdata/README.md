# Sophon 清单 golden 向量

- `manifest.bin`：普通清单，含两个 `Asset`（第一个带两个 `Chunk`，第二个是目录条目）。
- `patch_manifest.bin`：增量清单，覆盖 `PatchFile`、`DiffInfo`、`DiffFile`、`DeleteTag`、`DeleteCollection`、`DeleteFile` 与 `patch_mode`。

两份字节由 prost 生成一次后入库，测试直接解码并逐字段断言；同一运行时 encode→decode 的 round-trip 不作为验证。清单形状变化时重新生成：

```powershell
cargo test -p genshin-go-workbench --lib regenerate_golden_manifests -- --ignored
```
