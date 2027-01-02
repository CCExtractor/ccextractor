CMAKE ?= cmake
CTEST ?= ctest
BUILD_DIR ?= build
BUILD_TYPE ?= Debug

.PHONY: all test runtest clean

all: test

test: runtest
	$(CTEST) --test-dir "$(BUILD_DIR)" -C "$(BUILD_TYPE)" --output-on-failure --no-tests=error -R '^ccx_sentence_buffer$$'

runtest:
	$(CMAKE) -S ../src -B "$(BUILD_DIR)" -DCMAKE_BUILD_TYPE="$(BUILD_TYPE)" -DBUILD_TESTING=ON -DWITH_SENTENCE_BUFFER_TESTS=ON
	$(CMAKE) --build "$(BUILD_DIR)" --config "$(BUILD_TYPE)" --target ccx_sentence_buffer_test

clean:
	@if [ -f "$(BUILD_DIR)/CMakeCache.txt" ]; then \
		$(CMAKE) --build "$(BUILD_DIR)" --config "$(BUILD_TYPE)" --target clean; \
	fi
