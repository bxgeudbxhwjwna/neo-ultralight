#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/String.h>
#include <Ultralight/Buffer.h>

namespace ultralight {

class UL_CPP_EXPORT FileSystem {
public:
  virtual ~FileSystem() = default;
  virtual bool FileExists(const String& file_path) = 0;
  virtual String GetFileMimeType(const String& file_path) = 0;
  virtual String GetFileCharset(const String& file_path) = 0;
  virtual RefPtr<Buffer> OpenFile(const String& file_path) = 0;
};

} // namespace ultralight
