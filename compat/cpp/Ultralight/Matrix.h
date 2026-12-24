#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/Geometry.h>

#include <cmath>
#include <cstdint>

namespace ultralight {

struct vec4 { float x = 0.0f, y = 0.0f, z = 0.0f, w = 0.0f; };

struct UL_CPP_EXPORT Matrix4x4 {
  float data[16]{};
  void SetIdentity() {
    for (int i = 0; i < 16; ++i) data[i] = (i % 5 == 0) ? 1.0f : 0.0f;
  }
};

// alignas is understood consistently by MSVC, Clang, and GCC, including when
// a build defines _MSC_VER for compatibility with third-party source code.
struct UL_CPP_EXPORT alignas(16) Matrix {
  typedef double Aligned4x4[4][4];
  Aligned4x4 data{};
  Matrix() { SetIdentity(); }
  void SetIdentity() {
    for (int c=0;c<4;++c) for(int r=0;r<4;++r) data[c][r]=(c==r)?1.0:0.0;
  }
  void SetOrthographicProjection(double width, double height, bool flip_y) {
    SetIdentity(); data[0][0]=2.0/width; data[1][1]=(flip_y?2.0:-2.0)/height;
    data[3][0]=-1.0; data[3][1]=flip_y?-1.0:1.0;
  }
  void Set(const Matrix& other) { *this = other; }
  void Set(const Matrix4x4& other) {
    for(int c=0;c<4;++c) for(int r=0;r<4;++r) data[c][r]=other.data[c*4+r];
  }
  void Set(double a,double b,double c,double d,double e,double f) {
    SetIdentity(); data[0][0]=a;data[0][1]=b;data[1][0]=c;data[1][1]=d;data[3][0]=e;data[3][1]=f;
  }
  void Set(double m11,double m12,double m13,double m14,double m21,double m22,double m23,double m24,
           double m31,double m32,double m33,double m34,double m41,double m42,double m43,double m44) {
    data[0][0]=m11;data[0][1]=m12;data[0][2]=m13;data[0][3]=m14;
    data[1][0]=m21;data[1][1]=m22;data[1][2]=m23;data[1][3]=m24;
    data[2][0]=m31;data[2][1]=m32;data[2][2]=m33;data[2][3]=m34;
    data[3][0]=m41;data[3][1]=m42;data[3][2]=m43;data[3][3]=m44;
  }
  double m11()const{return data[0][0];} double m12()const{return data[0][1];}
  double m13()const{return data[0][2];} double m14()const{return data[0][3];}
  double m21()const{return data[1][0];} double m22()const{return data[1][1];}
  double m23()const{return data[1][2];} double m24()const{return data[1][3];}
  double m31()const{return data[2][0];} double m32()const{return data[2][1];}
  double m33()const{return data[2][2];} double m34()const{return data[2][3];}
  double m41()const{return data[3][0];} double m42()const{return data[3][1];}
  double m43()const{return data[3][2];} double m44()const{return data[3][3];}
  double a()const{return data[0][0];} double b()const{return data[0][1];}
  double c()const{return data[1][0];} double d()const{return data[1][1];}
  double e()const{return data[3][0];} double f()const{return data[3][1];}
  bool IsIdentity() const {
    for(int c=0;c<4;++c)for(int r=0;r<4;++r)if(data[c][r]!=(c==r?1.0:0.0))return false;
    return true;
  }
  bool IsIdentityOrTranslation() const {
    return a()==1&&b()==0&&c()==0&&d()==1&&data[0][2]==0&&data[0][3]==0&&
      data[1][2]==0&&data[1][3]==0&&data[2][0]==0&&data[2][1]==0&&data[2][2]==1&&
      data[2][3]==0&&data[3][2]==0&&data[3][3]==1;
  }
  bool IsAffine() const {
    return data[0][2]==0&&data[0][3]==0&&data[1][2]==0&&data[1][3]==0&&
      data[2][0]==0&&data[2][1]==0&&data[2][2]==1&&data[2][3]==0&&data[3][2]==0&&data[3][3]==1;
  }
  bool IsSimple() const { return IsAffine() && b()==0 && c()==0 && a()>=0 && d()>=0; }
  void Translate(double x,double y){e(e()+x);f(f()+y);}
  void Scale(double x,double y){data[0][0]*=x;data[0][1]*=x;data[1][0]*=y;data[1][1]*=y;}
  void Rotate(double theta) {
    double radians=theta*3.14159265358979323846/180.0;
    Rotate(std::cos(radians),std::sin(radians));
  }
  void Rotate(double x,double y) {
    double aa=a(),bb=b(),cc=c(),dd=d();
    data[0][0]=aa*x+cc*y;data[0][1]=bb*x+dd*y;
    data[1][0]=cc*x-aa*y;data[1][1]=dd*x-bb*y;
  }
  Matrix operator*(const Matrix& other) const {
    Matrix out; for(int c=0;c<4;++c)for(int r=0;r<4;++r){out.data[c][r]=0;
      for(int k=0;k<4;++k)out.data[c][r]+=data[k][r]*other.data[c][k];} return out;
  }
  Rect Transform(const Rect& rect) const {
    double x1=a()*rect.left+c()*rect.top+e(),y1=b()*rect.left+d()*rect.top+f();
    double x2=a()*rect.right+c()*rect.bottom+e(),y2=b()*rect.right+d()*rect.bottom+f();
    return {static_cast<float>(x1),static_cast<float>(y1),static_cast<float>(x2),static_cast<float>(y2)};
  }
private:
  void e(double value){data[3][0]=value;} void f(double value){data[3][1]=value;}
};

} // namespace ultralight
