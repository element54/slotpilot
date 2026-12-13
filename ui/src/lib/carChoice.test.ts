import { describe, expect, it } from 'vitest';
import { carClasses, carMakers, carModels, distinctValues, matchingValues } from './carChoice';

type Row = { maker: string | null; model: string | null; class: string | null };
const car = (maker: string | null, model: string | null, cls: string | null = null): Row => ({
  maker,
  model,
  class: cls,
});

describe('distinctValues', () => {
  it('drops empty values and trims the rest', () => {
    expect(distinctValues([null, '', '   ', ' Audi ', undefined])).toEqual(['Audi']);
  });

  it('keeps one spelling per value in any case, the most common one', () => {
    expect(distinctValues(['bmw', 'BMW', 'BMW ', 'Bmw'])).toEqual(['BMW']);
  });

  it('takes the spelling seen first on a tie', () => {
    expect(distinctValues(['porsche', 'Porsche'])).toEqual(['porsche']);
    expect(distinctValues(['Porsche', 'porsche'])).toEqual(['Porsche']);
  });

  it('sorts alphabetically, ignoring case', () => {
    expect(distinctValues(['Porsche', 'audi', 'BMW', 'Ärger'])).toEqual([
      'Ärger',
      'audi',
      'BMW',
      'Porsche',
    ]);
  });

  it('sorts numbers in text by their value', () => {
    expect(distinctValues(['GT10', 'GT3', 'GT2'])).toEqual(['GT2', 'GT3', 'GT10']);
  });
});

describe('matchingValues', () => {
  const values = ['Audi', 'BMW', 'Lamborghini'];

  it('offers everything while nothing is typed', () => {
    expect(matchingValues(values, '')).toEqual(values);
    expect(matchingValues(values, '  ')).toEqual(values);
  });

  it('keeps the values holding what was typed, in any case', () => {
    expect(matchingValues(values, 'b')).toEqual(['BMW', 'Lamborghini']);
    expect(matchingValues(values, ' AUD ')).toEqual(['Audi']);
    expect(matchingValues(values, 'ferrari')).toEqual([]);
  });
});

describe('car suggestions', () => {
  const cars = [
    car('Audi', 'R8 LMS', 'GT3'),
    car('audi', 'TT', 'gt3'),
    car('Audi', 'R8 LMS', 'GT3'),
    car('Porsche', '911 RSR', 'GTE'),
    car(null, 'Mystery', null),
  ];

  it('offers the makers used', () => {
    expect(carMakers(cars)).toEqual(['Audi', 'Porsche']);
  });

  it('offers the classes used', () => {
    expect(carClasses(cars)).toEqual(['GT3', 'GTE']);
  });

  it('offers every model while no maker is chosen', () => {
    expect(carModels(cars, null)).toEqual(['911 RSR', 'Mystery', 'R8 LMS', 'TT']);
    expect(carModels(cars, '  ')).toEqual(['911 RSR', 'Mystery', 'R8 LMS', 'TT']);
  });

  it("offers the chosen maker's models, the maker in any case", () => {
    expect(carModels(cars, 'AUDI ')).toEqual(['R8 LMS', 'TT']);
    expect(carModels(cars, 'Porsche')).toEqual(['911 RSR']);
  });

  it('offers no models for a maker not used yet', () => {
    expect(carModels(cars, 'Ferrari')).toEqual([]);
  });
});
