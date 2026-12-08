# Security Policy

## Supported versions

Security fixes are accepted against the default branch of this repository.

## Reporting a vulnerability

Please do **not** open a public issue for security-sensitive reports.

Instead, contact the maintainer privately and include:

- affected version / commit
- reproduction steps
- impact assessment
- any proof-of-concept limited to local desktop misuse

## Scope notes

This application launches the third-party `h3-ncnn-vulkan` executable and may
download large model assets from Hugging Face / ModelScope mirrors.

Reports that only concern upstream model licensing, GPU driver bugs, or
third-party CLI crashes should be filed with the respective upstream projects
unless this desktop wrapper mishandles paths, process arguments, or downloads.
