# 内置登录分发密钥

`gi.json` 为游戏登录阶段 XOR 分发密钥表，键是协议版本号（十进制字符串），值是 4096 字节密钥的 Base64。

- 来源：https://github.com/tawan475/irminsul/blob/2be9ee3ea270f6a0c261b5635033f0d870962dbd/keys/gi.json
- 上游许可：MIT
- 固定修订：`2be9ee3ea270f6a0c261b5635033f0d870962dbd`

运行时可在启动器可执行文件旁放置 `keys/gi.json` 覆盖同版本密钥；文件缺失或损坏时回退到这里的内置表并返回提示。
