# Unit tests

The Sentence Buffer suite uses CCExtractor's CMake build and the caption fixtures in `tests/samples`.

Install the usual CCExtractor build dependencies, including Rust, CMake 3.24 or later, and GPAC. The suite also needs Tesseract, Leptonica, and [Check](https://libcheck.github.io/check/). `pkg-config` must be able to find these libraries.

## Run the suite

Run this command from the repository root.

```sh
make -C tests
```

The Makefile configures a debug build in `tests/build`. These commands let you use an existing CMake build from the repository root.

```sh
cmake -S src -B build -DBUILD_TESTING=ON -DWITH_SENTENCE_BUFFER_TESTS=ON
cmake --build build --target ccx_sentence_buffer_test
ctest --test-dir build --output-on-failure -R '^ccx_sentence_buffer$'
```

The test option enables OCR so the suite can exercise the real bitmap-to-text path with the fixture text. For extra output from the tests, add `--verbose` to `ctest`.

## Debug the suite

After building with `make`, open `build/ccx_sentence_buffer_test` in `gdb` or `lldb` from the `tests` directory so the executable can find its fixtures. Use `run` to start the suite and `bt` to inspect a crash.
