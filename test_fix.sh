#!/bin/bash

echo "Testing the scale image bug fix..."

# Build the project
echo "Building project..."
cargo build
if [ $? -ne 0 ]; then
    echo "Build failed!"
    exit 1
fi

echo "Build successful!"

# Test with the available test image
echo "Testing with tmp/test_image.png..."
cargo run -- tmp/test_image.png --dir landscape

if [ $? -eq 0 ]; then
    echo "✓ Test passed! No assertion failure."
    echo "Output should be in pic/ directory"
    ls -la pic/
else
    echo "✗ Test failed with assertion error"
    exit 1
fi

# Test with another image if available
if [ -f "tmp/a_normal.jpg" ]; then
    echo "Testing with tmp/a_normal.jpg..."
    cargo run -- tmp/a_normal.jpg --dir portrait

    if [ $? -eq 0 ]; then
        echo "✓ Second test passed!"
    else
        echo "✗ Second test failed"
        exit 1
    fi
fi

echo "All tests completed successfully!"
