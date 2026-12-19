#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
更新器与发布清单的契约常量
"""

# 更新器当前支持的配置结构版本，清单的 schema_version 与它对齐
CONFIG_SCHEMA_VERSION = 4

# 更新器产物的验签公钥
UPDATE_PUBKEY = (
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEFDOEIwN0E1QThFMjY3MkQK"
    "UldRdForS29wUWVMckxUQjY3bVB0WHd2R1hmK1piVEpvRG5MTmVJaTZRdW0vbVRSQ1FXWUNENTAK"
)

# DEVELOP 源：本地联调服务的监听地址
DEVELOP_HOST = "localhost"
DEVELOP_PORT = 14652
DEVELOP_PREFIX = "/updater"
DEVELOP_BASE = f"http://{DEVELOP_HOST}:{DEVELOP_PORT}{DEVELOP_PREFIX}"
